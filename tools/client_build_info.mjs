import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

export function sourceRevision(repoRoot, env = process.env) {
  const supplied = env.ZUBSPACE_BUILD_COMMIT || null;
  const valid = value => /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(value);
  if (supplied && !valid(supplied)) throw new Error("ZUBSPACE_BUILD_COMMIT must be a full lowercase hexadecimal Git commit");
  let checkout = null;
  try {
    checkout = execFileSync("git", ["rev-parse", "--verify", "HEAD"],
      { cwd: repoRoot, env, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
  } catch { /* Source archives and container contexts may not include Git metadata. */ }
  if (checkout && !valid(checkout)) throw new Error("Git returned an invalid source revision");
  if (checkout && supplied && checkout.toLowerCase() !== supplied.toLowerCase())
    throw new Error("ZUBSPACE_BUILD_COMMIT does not match the checked-out source");
  const revision = supplied || checkout;
  if (!revision && env.ZUBSPACE_REQUIRE_BUILD_REVISION === "1")
    throw new Error("Container builds require ZUBSPACE_BUILD_COMMIT; use make docker-build or supply the full source revision");
  return revision?.toLowerCase() || "nogit";
}

// An optional label appended to the version, for a fork's own builds:
// ZUBSPACE_VERSION_SUFFIX=myfork shows "v0.1.4-myfork". Unset or empty
// keeps the plain Cargo version.
export function versionSuffix(env = process.env) {
  const suffix = env.ZUBSPACE_VERSION_SUFFIX || "";
  if (suffix && !/^[0-9A-Za-z][0-9A-Za-z.-]{0,31}$/.test(suffix))
    throw new Error("ZUBSPACE_VERSION_SUFFIX must be 1-32 letters, digits, dots or hyphens, starting with a letter or digit");
  return suffix;
}

// An optional browser title, for a fork's own builds:
// ZUBSPACE_PAGE_TITLE="17th Parallel" replaces the page's <title> (and the
// matching share-card titles). Unset or empty keeps the stock title.
export function pageTitle(env = process.env) {
  const title = (env.ZUBSPACE_PAGE_TITLE || "").trim();
  if (title.length > 120 || /[\u0000-\u001f\u007f]/.test(title))
    throw new Error("ZUBSPACE_PAGE_TITLE must be at most 120 characters with no control characters");
  return title;
}

// An optional http(s) link, checked so it can go into an href attribute.
function linkUrl(env, name) {
  const value = (env[name] || "").trim();
  if (!value) return "";
  let url;
  try { url = new URL(value); } catch { url = null; }
  if (!url || !/^https?:$/.test(url.protocol) || value.length > 300 || /[\s"<>\u0000-\u001f\u007f]/.test(value))
    throw new Error(`${name} must be an http:// or https:// URL of at most 300 characters`);
  return url.href;
}

// An optional replacement for the GitHub source links, for a fork's own
// builds: ZUBSPACE_SOURCE_URL=https://github.com/me/zubspace. A link off
// github.com is labelled "Source" instead of "GitHub".
export function sourceUrl(env = process.env) {
  return linkUrl(env, "ZUBSPACE_SOURCE_URL");
}

// An optional link to the zone's own home page beside the source link:
// ZUBSPACE_HOME_URL sets where it goes and ZUBSPACE_HOME_TITLE its text
// (default "Home page"). A title without a URL is an error.
export function homeLink(env = process.env) {
  const url = linkUrl(env, "ZUBSPACE_HOME_URL");
  const title = (env.ZUBSPACE_HOME_TITLE || "").trim();
  if (title.length > 60 || /[\u0000-\u001f\u007f]/.test(title))
    throw new Error("ZUBSPACE_HOME_TITLE must be at most 60 characters with no control characters");
  if (title && !url) throw new Error("ZUBSPACE_HOME_TITLE needs ZUBSPACE_HOME_URL");
  return url ? { url, title: title || "Home page" } : null;
}

const STOCK_SOURCE_URL = "https://github.com/pkieltyka/zubspace";

const escapeHtml = text => text.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

// Stamp the HTML before serving/packaging so the footer needs no extra request.
export function clientBuildInfo(repoRoot, env = process.env) {
  const cargo = fs.readFileSync(path.join(repoRoot, "Cargo.toml"), "utf8");
  const cargoVersion = cargo.match(/^version\s*=\s*"([0-9A-Za-z.+-]+)"/m)?.[1];
  if (!cargoVersion) throw new Error("Cargo package version is missing");
  const suffix = versionSuffix(env);
  const appVersion = suffix ? `${cargoVersion}-${suffix}` : cargoVersion;
  return {
    appVersion,
    commit: sourceRevision(repoRoot, env).slice(0, 8),
    title: pageTitle(env),
    source: sourceUrl(env),
    home: homeLink(env),
  };
}

export function stampClientBuildInfo(html, { appVersion, commit, title = "", source = "", home = null }) {
  let stamped = html.replace('id="menu-build">Development build', `id="menu-build">v${appVersion} · ${commit}`);
  if (source) {
    const href = escapeHtml(source);
    const onGitHub = new URL(source).hostname === "github.com";
    stamped = stamped
      .replaceAll(`href="${STOCK_SOURCE_URL}"`, `href="${href}"`)
      .replace(/(id="menu-source"[^>]*>)GitHub /, (_, open) => `${open}${onGitHub ? "GitHub" : "Source"} `)
      .replace("Explore the source on GitHub", onGitHub ? "Explore the source on GitHub" : "Explore the source");
  }
  if (home) {
    const link = `<span aria-hidden="true">·</span><a id="menu-home" href="${escapeHtml(home.url)}" target="_blank" rel="noopener noreferrer">${escapeHtml(home.title)} <span aria-hidden="true">↗</span></a>`;
    stamped = stamped.replace(/(<a id="menu-source"[^>]*>.*?<\/a>)/, (_, sourceLink) => `${sourceLink}${link}`);
  }
  if (title) {
    const safe = escapeHtml(title);
    stamped = stamped
      .replace(/<title>[^<]*<\/title>/, () => `<title>${safe}</title>`)
      .replace(/(<meta (?:property="og:title"|name="twitter:title") content=")[^"]*(")/g, (_, open, close) => `${open}${safe}${close}`);
  }
  return stamped;
}
