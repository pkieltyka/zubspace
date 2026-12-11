#!/usr/bin/env node

// One real Chrome client plays 17th Parallel's team rules with genuine keys:
// it flies onto a turf flag and the server claims it for its team, holds it
// until the timed flag payout arrives ("Reward: N points" and the flag points
// on its score), then flies onto the soccer ball, carries it into the goal its
// team scores in, shoots it with Insert (the Warp key), and sees its team's
// goal count rise and the goal reward land on its score.
//
// The zone is assembled at run time from 17th Parallel's own arena.conf with
// three test-only changes, so the gate does not wait a minute per payout or
// chase a randomly placed ball: [Periodic] and [Territory] pay every 5 s with
// one player enough, and the ball spawns exactly at the map centre. The map is
// open space carrying 17th Parallel's tileset, one turf flag and a 4x4 goal on
// each side of the centre. Everything else (teams, turf claim, payout formula,
// soccer mode, goal reward, ball physics) is the shipped zone's.

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

import {
  freePort,
  repoRoot,
  sleep,
  startRealServer,
  startStaticServer,
  stopProcess,
  waitForServerListening,
} from "../../tools/browser_firefox_rtc_smoke.mjs";
import { assertMachineHeadroom } from "../../tools/e2e_gate_hygiene.mjs";
import {
  driveClientToWorldTarget,
  openChromeClient,
  startChrome,
  waitUntil,
} from "./combat_replay.mjs";
import { createFocusedBrowserEvidence } from "./focused_browser_evidence.mjs";

const wasmPath = "target/wasm32-unknown-unknown/debug/zubspace.wasm";
const zone = "team-turf-test";
const sourceZone = "assets/zones/17th-parallel";
const zoneRoot = path.join("/tmp", `zubspace-team-turf-zone-${process.pid}`);
const TILE = 16;
const FLAG_TILE = { x: 512, y: 496 };
const BALL_TILE = { x: 512, y: 512 };
// Mode 1: even frequencies score in goals with x >= 512, odd ones in x < 512.
const EAST_GOAL = { x0: 530, y0: 510 };
const WEST_GOAL = { x0: 490, y0: 510 };
const PAYOUT_TICKS = 500;
// 17th Parallel's [Territory] RewardPoints and [Soccer] Reward.
const TERRITORY_POINTS = 240;
const GOAL_REWARD = 5000;

const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");
const tileRecord = (x, y, id) => {
  const record = Buffer.alloc(4);
  record.writeUInt32LE((x | (y << 12) | (id << 24)) >>> 0);
  return record;
};

function replaceSection(text, section, body) {
  const pattern = new RegExp(`^\\[${section}\\]\\r?\\n[\\s\\S]*?(?=^\\[|(?![\\s\\S]))`, "m");
  if (!pattern.test(text)) throw new Error(`17th Parallel arena.conf has no [${section}]`);
  return text.replace(pattern, `[${section}]\n${body}\n\n`);
}

export function createTeamTurfZone(root) {
  const directory = path.join(root, zone);
  fs.mkdirSync(directory, { recursive: true });
  const source = fs.readFileSync(path.join(repoRoot, sourceZone, "pub.lvl"));
  const tilesetBytes = source.readUInt32LE(2);
  const records = [tileRecord(FLAG_TILE.x, FLAG_TILE.y, 170)];
  for (const goal of [EAST_GOAL, WEST_GOAL]) {
    for (let dy = 0; dy < 4; dy++) {
      for (let dx = 0; dx < 4; dx++) records.push(tileRecord(goal.x0 + dx, goal.y0 + dy, 172));
    }
  }
  const map = Buffer.concat([source.subarray(0, tilesetBytes), ...records]);
  let settings = fs.readFileSync(path.join(repoRoot, sourceZone, "arena.conf"), "latin1");
  settings = replaceSection(
    settings,
    "Periodic",
    `RewardDelay=${PAYOUT_TICKS}\nRewardMinimumPlayers=1\nRewardPoints=43`,
  );
  settings = replaceSection(
    settings,
    "Territory",
    `RewardDelay=${PAYOUT_TICKS}\nRewardBaseFlags=1\nRewardMinimumPlayers=1\nRewardPoints=${TERRITORY_POINTS}`,
  );
  settings = settings.replace(
    /^\[Soccer\]\r?\n/m,
    `[Soccer]\nSpawnX=${BALL_TILE.x}\nSpawnY=${BALL_TILE.y}\nSpawnRadius=0\n`,
  );
  const settingsBytes = Buffer.from(settings, "latin1");
  const news = Buffer.from("Team turf fixture zone\n");
  for (const [name, bytes] of [["map.lvl", map], ["arena.conf", settingsBytes], ["news.txt", news]]) {
    fs.writeFileSync(path.join(directory, name), bytes);
  }
  fs.writeFileSync(
    path.join(directory, "zone.bundle"),
    [
      "version=1",
      `id=${zone}`,
      "display_name=Team Turf Test",
      "map=map.lvl",
      `map_sha256=${sha256(map)}`,
      "settings=arena.conf",
      `settings_sha256=${sha256(settingsBytes)}`,
      "news=news.txt",
      `news_sha256=${sha256(news)}`,
      "",
    ].join("\n"),
  );
}

const center = (tile) => ({ x: tile.x * TILE + TILE / 2, y: tile.y * TILE + TILE / 2 });

async function teamState(client) {
  let lastError = null;
  for (let attempt = 0; attempt < 24; attempt++) {
    try {
      const state = await client.metricsState();
      const metrics = state.uiMetrics;
      if (!metrics) throw new Error("no client metrics yet");
      const self = metrics.selfPlayerId ?? null;
      const row = (metrics.scoreboardPlayers || []).find((entry) => entry.id === self) || null;
      return {
        self,
        team: metrics.playerFrequency ?? null,
        x: metrics.playerX ?? null,
        y: metrics.playerY ?? null,
        flags: metrics.turfFlags || [],
        balls: metrics.powerballs || [],
        scores: metrics.soccerScores || {},
        flagPoints: row ? row.score - row.killPoints : null,
        notifications: metrics.notificationMessages || [],
      };
    } catch (error) {
      lastError = error;
      await sleep(250);
    }
  }
  throw new Error(`client metrics unavailable: ${lastError?.message}`);
}

async function openReadyClient(chrome, url, attempts = 6) {
  let lastError = null;
  for (let attempt = 0; attempt < attempts; attempt++) {
    try {
      const client = await openChromeClient(chrome, url);
      await client.enterShip();
      return client;
    } catch (error) {
      lastError = error;
      await sleep(2_000);
    }
  }
  throw new Error(`${chrome.label} never entered a ship: ${lastError?.message}`);
}

async function main() {
  if (!fs.existsSync(path.join(repoRoot, wasmPath))) {
    throw new Error(`missing ${wasmPath}; run make build-client first`);
  }
  assertMachineHeadroom("team turf and soccer gate", {});
  const evidence = createFocusedBrowserEvidence({ e2eScript: "tests/e2e/team_turf_soccer.mjs" });
  const serverPort = await freePort();
  const chromePort = await freePort();
  const staticServer = await startStaticServer();
  createTeamTurfZone(zoneRoot);
  // No bots: a bot would claim the flag back or take the ball.
  const server = startRealServer(serverPort, { zone, zoneRoot, botCount: 0 });
  const chrome = startChrome(chromePort, "team-turf");
  let client = null;
  let url = null;
  const stages = [];
  const stage = (name, detail = {}) => {
    stages.push({ name, at: Date.now(), ...detail });
    console.log(`team-turf stage: ${name} ${JSON.stringify(detail)}`);
  };
  try {
    await waitForServerListening(serverPort, server.child, server.logs);
    const zoneInfo = await (await fetch(`http://127.0.0.1:${serverPort}/v1/zones/${zone}`)).json();
    if (zoneInfo.free_for_all !== false) {
      throw new Error(`the fixture zone must play teams: ${JSON.stringify(zoneInfo)}`);
    }
    const rtcUrl = `http://127.0.0.1:${serverPort}/v1/rtc/offer`;
    url =
      `http://127.0.0.1:${staticServer.port}/index.html?rtc=${encodeURIComponent(rtcUrl)}` +
      `&password=secret&arena=${encodeURIComponent(zone)}&trace=1&name=turfpilot`;
    client = await openReadyClient(chrome, url);
    let state = null;
    await waitUntil(
      "a scoped pilot on a team, with the turf flag and the ball presented",
      async () => {
        state = await teamState(client);
        return state.self != null && (state.team === 0 || state.team === 1) &&
          state.flags.length === 1 && state.balls.length === 1;
      },
      90_000,
    );
    const team = state.team;
    stage("joined", { self: state.self, team, flags: state.flags, balls: state.balls });
    if (state.flags[0].owner === team) throw new Error("the turf flag started owned by the pilot's team");

    // The client places turf flags on the map's flag tiles; ownership arrives
    // in the join bootstrap before the downloaded map is installed, so this
    // also proves the flag is re-placed once the real map is in.
    const flagPoint = center(FLAG_TILE);
    await waitUntil(
      "the client presents the turf flag on its map tile",
      async () => {
        state = await teamState(client);
        return Math.abs(state.flags[0].x - flagPoint.x) <= 1 && Math.abs(state.flags[0].y - flagPoint.y) <= 1;
      },
      30_000,
    );

    // 1. Claim the turf flag by flying over it.
    let claimed = false;
    for (const offset of [{ x: 0, y: 0 }, { x: 0, y: 6 }, { x: 6, y: 0 }]) {
      await driveClientToWorldTarget(
        client, { x: flagPoint.x + offset.x, y: flagPoint.y + offset.y }, 45_000, false, 8);
      try {
        await waitUntil(
          "the server claims the turf flag for the pilot's team",
          async () => (state = await teamState(client)).flags[0].owner === team,
          10_000,
        );
        claimed = true;
        break;
      } catch (error) {
        stage("no claim yet", { x: state.x, y: state.y, flag: state.flags[0] });
      }
    }
    if (!claimed) throw new Error(`the turf flag was never claimed: ${JSON.stringify(state)}`);
    stage("flag claimed", { owner: state.flags[0].owner, x: state.x, y: state.y });

    // 2. Hold it until a payout: 240 per flag from [Territory], to flag points.
    const pointsAtClaim = state.flagPoints ?? 0;
    await waitUntil(
      "a territory payout reaches the pilot",
      async () => {
        state = await teamState(client);
        return state.notifications.some((message) => message.includes(`Reward: ${TERRITORY_POINTS} points`)) &&
          state.flagPoints >= pointsAtClaim + TERRITORY_POINTS;
      },
      PAYOUT_TICKS * 10 * 3,
    );
    stage("territory payout", { flagPoints: state.flagPoints, notifications: state.notifications.slice(-4) });

    // 3. Pick the ball up by flying onto it.
    const pointsBeforeGoal = state.flagPoints;
    const ball = state.balls[0];
    await driveClientToWorldTarget(client, { x: ball.x, y: ball.y }, 45_000, false, 16);
    await waitUntil(
      "the pilot carries the ball",
      async () => {
        state = await teamState(client);
        return state.balls[0]?.carried === true && state.balls[0]?.owner === state.self;
      },
      15_000,
    );
    stage("ball carried", { ball: state.balls[0] });

    // 4. Carry it into the goal the team scores in and shoot it there.
    const goal = team % 2 === 0 ? EAST_GOAL : WEST_GOAL;
    const goalPoint = { x: (goal.x0 + 2) * TILE, y: (goal.y0 + 2) * TILE };
    await driveClientToWorldTarget(client, goalPoint, 45_000, false, 10);
    state = await teamState(client);
    stage("at goal", { x: state.x, y: state.y, goalPoint, ball: state.balls[0] });
    const scoreBefore = state.scores[String(team)] ?? 0;
    await client.hold("Insert", 80);
    try {
      await waitUntil(
        "the goal counts for the pilot's team and pays the goal reward",
        async () => {
          state = await teamState(client);
          return (state.scores[String(team)] ?? 0) === scoreBefore + 1 &&
            state.flagPoints >= pointsBeforeGoal + GOAL_REWARD;
        },
        15_000,
      );
    } catch (error) {
      const serverLines = server.logs.join("").split("\n")
        .filter((line) => /objective|powerball|ball|goal|reject/i.test(line)).slice(-30);
      throw new Error(`${error.message}\nstate after Insert: ${JSON.stringify({
        x: state.x, y: state.y, balls: state.balls, scores: state.scores, flagPoints: state.flagPoints,
        notifications: state.notifications.slice(-6) })}\nserver lines:\n${serverLines.join("\n")}`);
    }
    stage("goal scored", { scores: state.scores, flagPoints: state.flagPoints });

    const result = await evidence.succeed(
      { ok: true, zone, team, stages, final: state },
      {
        server,
        serverPort,
        staticServer,
        urls: [url],
        clients: [{ label: "pilot", client }],
        extraLogs: { chrome: chrome.logs },
        disconnect: async () => {
          await client?.evaluate("window.__zubspaceSendDisconnectForTest?.(); true").catch(() => {});
        },
      },
    );
    console.log(`team turf and soccer gate passed\n${JSON.stringify(result, null, 2)}`);
  } finally {
    await client?.close().catch(() => {});
    await Promise.all([stopProcess(chrome.child), stopProcess(server.child)]).catch(() => {});
    fs.rmSync(chrome.userDataDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 150 });
    staticServer.server.close();
    fs.rmSync(zoneRoot, { recursive: true, force: true });
  }
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  main().catch((error) => {
    console.error(error.stack || error.message);
    process.exit(1);
  });
}

export { main };
