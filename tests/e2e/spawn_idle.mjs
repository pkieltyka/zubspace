#!/usr/bin/env node
import assert from "node:assert/strict";
import fs from "node:fs";
import { freePort, sleep, startRealServer, startStaticServer, stopProcess,
  waitForServerListening } from "../../tools/browser_firefox_rtc_smoke.mjs";
import { openChromeClient, startChrome, waitForChrome, waitUntil, waitForPlayersReady,
  fireUntilDamage, parseServerDamageEvents, browserE2eFailureFooter } from "./combat_replay.mjs";
import { parseServerDeathEvents } from "../../tools/server_events.mjs";
import { createFocusedBrowserEvidence } from "./focused_browser_evidence.mjs";
import { createWeaponLifecycleFixture } from "./weapon_lifecycle_fixture.mjs";

// The real 120-second server policy, genuine keyboard input and ordinary RTC.
// An idle player is moved to spectator only once they have been idle for over
// two minutes *and* another player has killed them: an idle player who is
// still alive keeps their ship. Native tests cover short-idle kills, repeated
// idle deaths and exact loading pauses.
async function main() {
  const evidence = createFocusedBrowserEvidence({ e2eScript: "tests/e2e/spawn_idle.mjs" });
  // Both players spawn at one stationary origin so the kill needs no flight.
  // Shipping randomized spawns are unchanged; weapons and timers are stock.
  const fixture = createWeaponLifecycleFixture({ spawnRegion: { x: 512, y: 512, radius: 0 } });
  const port = await freePort();
  const staticServer = await startStaticServer({ rtcOfferUrl: `http://127.0.0.1:${port}/v1/rtc/offer` });
  const server = startRealServer(port, { botCount: 0, zoneRoot: fixture.root, env: {
    ZUBSPACE_SERVER_ALLOW_ZONE_OVERRIDES: "1",
    ZUBSPACE_SERVER_LOG_FORMAT: "json", ZUBSPACE_SERVER_QA_TRACE_UPLOAD: "1",
  } });
  const browsers = [], clients = [], urls = [], checkpoints = [], screenshots = {};
  const local = async client => (await client.metricsState()).uiMetrics;
  const capture = () => ({ server, serverPort: port, staticServer, urls,
    clients: clients.map((client, i) => ({ label: ["shooter", "idle"][i], client })),
    extraScreenshots: screenshots,
    extraLogs: { checkpoints: JSON.stringify(checkpoints, null, 2), fixture: JSON.stringify(fixture),
      ...Object.fromEntries(browsers.map((browser, i) => [`browser-${i}`, browser.logs])) },
    disconnect: async () => { await Promise.all(clients.map(client =>
      client.evaluate("window.__zubspaceSendDisconnectForTest?.(); true").catch(() => {}))); },
  });
  async function join(name) {
    const browser = startChrome(await freePort(), name); browsers.push(browser);
    await waitForChrome(browser);
    const url = `http://127.0.0.1:${staticServer.port}/?arena=chaos-zone&password=secret&trace=1&packetlog=1&name=${name}`;
    urls.push(url);
    const client = await openChromeClient(browser, url); clients.push(client);
    await client.enterShip();
    await waitUntil(`${name} controllable`, async () => {
      const m = await local(client);
      return m.gameplayStepReady && m.playerAlive && m.localGameplayState.authorityPhase === "Live";
    }, 20_000);
    return client;
  }
  const spawnIdleDecisions = () => server.logs.join("").split("\n").filter(Boolean)
    .map(line => { try { return JSON.parse(line); } catch { return null; } })
    .filter(line => line?.fields?.event === "spawn_idle_spectator");
  try {
    await waitForServerListening(port, server.child, server.logs);
    const shooter = await join("ShooterGrace");
    // The idle participant receives no gameplay action until its spectator return.
    const idle = await join("IdleGrace");
    await waitForPlayersReady(shooter, idle, server);
    const initial = await local(idle), started = Date.now();
    const shooterLife = (await local(shooter)).playerLifeSeq;
    checkpoints.push({ stage: "idle-ready", at: started, initial, shooter: await local(shooter) });
    // Phase 1: idle and alive past the two-minute grace keeps the ship.
    let nextCheckpoint = started + 15_000;
    while (Date.now() - started < 125_000) {
      const [idleState, shooterState] = await Promise.all([local(idle), local(shooter)]);
      assert.equal(idleState.playerLifeSeq, initial.playerLifeSeq, "the idle life is never ended while nobody kills it");
      assert.equal(idleState.localGameplayState.authorityPhase, "Live", "an idle player who is still alive keeps their ship");
      assert.equal(shooterState.playerLifeSeq, shooterLife);
      assert.equal(shooterState.localGameplayState.authorityPhase, "Live");
      if (Date.now() >= nextCheckpoint) {
        const elapsedMs = Date.now() - started;
        checkpoints.push({ stage: "waiting", elapsedMs, idle: idleState, shooter: shooterState });
        console.log(JSON.stringify({ stage: "spawn-idle-wait", elapsedMs }));
        nextCheckpoint += 15_000;
      }
      await sleep(500);
    }
    assert.equal(spawnIdleDecisions().length, 0, "no idle move before a kill");
    // Phase 2: a genuine-key kill by the other player moves the long-idle victim.
    const shooterId = (await local(shooter)).selfPlayerId;
    const beforeDeaths = parseServerDeathEvents(server.logs).length;
    const hit = await fireUntilDamage({ label: "kill the long-idle player", shooter, victim: idle,
      server, shooterId, victimId: initial.selfPlayerId,
      sinceCount: parseServerDamageEvents(server.logs).length, requireLethal: true, singlePressMs: 60 });
    await waitUntil("exact committed death", async () => parseServerDeathEvents(server.logs).length > beforeDeaths, 3000);
    const death = parseServerDeathEvents(server.logs).slice(beforeDeaths)[0];
    assert.equal(death.damageSeq, hit.event.damageSeq);
    const killedAt = Date.now();
    let forced = null;
    await waitUntil("killed long-idle player becomes spectator", async () => {
      const idleState = await local(idle);
      if (idleState.localGameplayState.authorityPhase === "Spectating" && idleState.localGameplayState.observerReady) {
        forced = { at: Date.now(), state: idleState, shooter: await local(shooter) };
        return true;
      }
      return false;
    }, 10_000);
    assert.ok(forced.at - started >= 120_000, "the actual two-minute grace must be served");
    assert.ok(forced.state.playerLifeSeq > initial.playerLifeSeq, "the killed life is over");
    assert.equal(forced.state.selfPlayerId, initial.selfPlayerId);
    assert.equal(forced.state.localGameplayState.connectionQualityHoldRemainingMs, null);
    assert.equal(forced.state.notificationMessages.filter(message =>
      message === "Moved to spectator: idle for over two minutes when killed.").length, 1);
    assert.equal(forced.shooter.localGameplayState.authorityPhase, "Live", "the killer keeps playing");
    checkpoints.push({ stage: "forced", death, afterKillMs: forced.at - killedAt, ...forced });
    screenshots["idle-spectator"] = await idle.screenshot();
    if (!(await local(idle)).localGameplayState.menuVisible) await idle.press("Escape");
    await idle.press("1");
    await waitUntil("idle spectator returns immediately without a quality hold", async () => {
      const m = await local(idle);
      assert.equal(m.selfPlayerId, initial.selfPlayerId);
      return m.playerAlive && m.gameplayStepReady && m.localGameplayState.authorityPhase === "Live";
    }, 15_000);
    const beforeMove = await local(idle);
    await idle.press("ArrowUp", 500);
    const afterMove = await local(idle);
    assert.ok(Math.hypot(afterMove.playerX - beforeMove.playerX, afterMove.playerY - beforeMove.playerY) > 3);
    assert.equal(afterMove.localGameplayState.connectionQualityHoldRemainingMs, null);
    checkpoints.push({ stage: "returned-and-moved", state: afterMove });
    const decisions = spawnIdleDecisions();
    assert.equal(decisions.length, 1, "only the killed long-idle player is moved, exactly once");
    assert.equal(decisions[0].fields.player_id, initial.selfPlayerId);
    console.log(JSON.stringify(await evidence.succeed({ ok: true, forcedAfterMs: forced.at - started,
      afterKillMs: forced.at - killedAt, decisions, fixture: fixture.description,
      coverage: "real two-minute idle life kept alive past the grace, genuine-key lethal kill by another player, exact one-life forced spectator, clear reason, no quality hold, killer unaffected, immediate menu return and genuine thrust; short-idle kills, repeated death and loading boundaries are native coverage" }, capture()), null, 2));
  } catch (error) {
    const artifacts = await evidence.fail(error, capture());
    console.error(browserE2eFailureFooter(artifacts)); throw error;
  } finally {
    await Promise.all(clients.map(client => client.close().catch(() => {})));
    await Promise.all([...browsers.map(browser => stopProcess(browser.child)), stopProcess(server.child)]).catch(() => {});
    for (const browser of browsers) fs.rmSync(browser.userDataDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 150 });
    staticServer.server.close();
    fs.rmSync(fixture.root, { recursive: true, force: true });
  }
}
main().catch(error => { console.error(error.stack || error); process.exitCode = 1; });
