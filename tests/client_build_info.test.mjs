import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync } from "node:child_process";
import test from "node:test";
import { clientBuildInfo, sourceRevision, stampClientBuildInfo } from "../tools/client_build_info.mjs";

const cleanEnv = () => ({ ...process.env, ZUBSPACE_BUILD_COMMIT: "", ZUBSPACE_REQUIRE_BUILD_REVISION: "", ZUBSPACE_VERSION_SUFFIX: "", ZUBSPACE_PAGE_TITLE: "", ZUBSPACE_SOURCE_URL: "", ZUBSPACE_HOME_URL: "", ZUBSPACE_HOME_TITLE: "" });
function fixture(t, git = false) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "zubspace-build-info-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  fs.writeFileSync(path.join(root, "Cargo.toml"), '[package]\nname = "test"\nversion = "1.2.3"\n');
  if (git) {
    const run = (...args) => execFileSync("git", args, { cwd: root, env: cleanEnv(), stdio: "pipe" });
    run("init", "--quiet");run("config", "user.name", "Build Test");run("config", "user.email", "build@example.invalid");
    run("config", "core.hooksPath", "/dev/null");run("config", "commit.gpgsign", "false");
    run("add", ".");run("commit", "--quiet", "-m", "fixture");
  }
  return root;
}

test("checkout revision and eight-character footer agree with Git", t => {
  const root = fixture(t, true), env = cleanEnv();
  const head = execFileSync("git", ["rev-parse", "HEAD"], { cwd: root, env, encoding: "utf8" }).trim();
  assert.equal(sourceRevision(root, env), head);
  const info = clientBuildInfo(root, env);
  assert.deepEqual(info, { appVersion: "1.2.3", commit: head.slice(0, 8), title: "", source: "", home: null });
  assert.equal(stampClientBuildInfo('<span id="menu-build">Development build</span>', info), `<span id="menu-build">v1.2.3 · ${head.slice(0, 8)}</span>`);
  assert.equal(sourceRevision(root, { ...env, ZUBSPACE_BUILD_COMMIT: head }), head);
  assert.throws(() => sourceRevision(root, { ...env, ZUBSPACE_BUILD_COMMIT: "a".repeat(40) === head ? "b".repeat(40) : "a".repeat(40) }), /does not match/);
});

test("container/archive revision needs no Git directory and supports full Git hash formats", t => {
  const root = fixture(t);
  for (const revision of ["0123456789abcdef".repeat(2) + "01234567", "0123456789abcdef".repeat(4)]) {
    const env = { ...cleanEnv(), ZUBSPACE_BUILD_COMMIT: revision, ZUBSPACE_REQUIRE_BUILD_REVISION: "1" };
    assert.equal(sourceRevision(root, env), revision);
    assert.equal(clientBuildInfo(root, env).commit, revision.slice(0, 8));
  }
  assert.equal(fs.existsSync(path.join(root, ".git")), false);
});

test("ordinary source archives report unknown honestly; container builds reject missing revision", t => {
  const root = fixture(t), env = cleanEnv();
  assert.equal(sourceRevision(root, env), "nogit");
  assert.throws(() => sourceRevision(root, { ...env, ZUBSPACE_REQUIRE_BUILD_REVISION: "1" }), /Container builds require/);
  for (const revision of ["nogit", "deadbeef", "A".repeat(40), "a".repeat(39), "a".repeat(41), "<script>", "a".repeat(40) + "\n"])
    assert.throws(() => sourceRevision(root, { ...env, ZUBSPACE_BUILD_COMMIT: revision }), /full lowercase hexadecimal/);
});

test("an optional version suffix labels a fork's builds and is off by default", t => {
  const root = fixture(t), env = cleanEnv();
  assert.equal(clientBuildInfo(root, env).appVersion, "1.2.3");
  assert.equal(clientBuildInfo(root, { ...env, ZUBSPACE_VERSION_SUFFIX: "myfork" }).appVersion, "1.2.3-myfork");
  for (const suffix of ["-x", "has space", "<b>", "a".repeat(33), "ünï"])
    assert.throws(() => clientBuildInfo(root, { ...env, ZUBSPACE_VERSION_SUFFIX: suffix }), /ZUBSPACE_VERSION_SUFFIX/);
});

test("an optional page title replaces the browser and share titles, escaped", t => {
  const root = fixture(t), env = cleanEnv();
  const html = '<title>Stock</title><meta property="og:title" content="Stock" /><meta name="twitter:title" content="Stock" /><p id="menu-build">Development build</p>';
  const plain = stampClientBuildInfo(html, clientBuildInfo(root, env));
  assert.match(plain, /<title>Stock<\/title>/);
  const custom = stampClientBuildInfo(html, clientBuildInfo(root, { ...env, ZUBSPACE_PAGE_TITLE: "17th Parallel & <Friends>" }));
  assert.match(custom, /<title>17th Parallel &amp; &lt;Friends&gt;<\/title>/);
  assert.equal(custom.match(/content="17th Parallel &amp; &lt;Friends&gt;"/g).length, 2);
  for (const title of ["a".repeat(121), "line\nbreak"])
    assert.throws(() => clientBuildInfo(root, { ...env, ZUBSPACE_PAGE_TITLE: title }), /ZUBSPACE_PAGE_TITLE/);
});

test("optional source and zone home links, escaped and validated", t => {
  const root = fixture(t), env = cleanEnv();
  const html = '<span id="menu-build">Development build</span><a id="menu-source" href="https://github.com/pkieltyka/zubspace" target="_blank">GitHub <span>↗</span></a></div>'
    + '<a class="credits-source" href="https://github.com/pkieltyka/zubspace">Explore the source on GitHub <span>↗</span></a>';
  const stock = stampClientBuildInfo(html, clientBuildInfo(root, env));
  assert.equal(stock.match(/github\.com\/pkieltyka\/zubspace/g).length, 2);
  assert.doesNotMatch(stock, /menu-home/);

  const fork = stampClientBuildInfo(html, clientBuildInfo(root, { ...env, ZUBSPACE_SOURCE_URL: "https://github.com/me/zubspace" }));
  assert.equal(fork.match(/href="https:\/\/github\.com\/me\/zubspace"/g).length, 2);
  assert.match(fork, />GitHub <span/);
  assert.match(fork, /Explore the source on GitHub/);

  const elsewhere = stampClientBuildInfo(html, clientBuildInfo(root, {
    ...env, ZUBSPACE_SOURCE_URL: "https://git.example.org/zub?a=1&b=2", ZUBSPACE_HOME_URL: "https://example.org/", ZUBSPACE_HOME_TITLE: "Halo <43> & Co",
  }));
  assert.match(elsewhere, /href="https:\/\/git\.example\.org\/zub\?a=1&amp;b=2"/);
  assert.match(elsewhere, />Source <span/);
  assert.match(elsewhere, />Explore the source <span/);
  assert.match(elsewhere, /<\/a><span aria-hidden="true">·<\/span><a id="menu-home" href="https:\/\/example\.org\/" target="_blank" rel="noopener noreferrer">Halo &lt;43&gt; &amp; Co <span aria-hidden="true">↗<\/span><\/a><\/div>/);

  const untitled = stampClientBuildInfo(html, clientBuildInfo(root, { ...env, ZUBSPACE_HOME_URL: "http://zone.example/" }));
  assert.match(untitled, /id="menu-home"[^>]*>Home page </);

  for (const url of ["javascript:alert(1)", "ftp://x.example/", "not a url", 'https://x.example/"onload=', "https://x.example/" + "a".repeat(300)])
    assert.throws(() => clientBuildInfo(root, { ...env, ZUBSPACE_SOURCE_URL: url }), /ZUBSPACE_SOURCE_URL/);
  assert.throws(() => clientBuildInfo(root, { ...env, ZUBSPACE_HOME_TITLE: "Orphan" }), /needs ZUBSPACE_HOME_URL/);
  assert.throws(() => clientBuildInfo(root, { ...env, ZUBSPACE_HOME_URL: "https://x.example/", ZUBSPACE_HOME_TITLE: "a".repeat(61) }), /ZUBSPACE_HOME_TITLE/);
});
