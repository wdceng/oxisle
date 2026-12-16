// The advisories at a hash (README.md, Advisories), from the project's
// root as the working folder: cargo audit over each lock the settings'
// ci_locks names (CI_LOCKS), the accepted ones left out by
// .cargo/audit.toml, then, where the project has npm packages (CI_NPM),
// npm's held against the accepted list, since npm has no ignore file. Each
// runs whatever the one before found. Its last line is the results log's:
// "green: accepted alone", or "red:" and the ids no one accepted, each
// cargo id with its crate and lock; an accepted id npm no longer reports
// is named in it too.
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

// The list whose "Accepted advisories" section holds the npm ids the
// project accepts under `### npm`, from the project's root.
export const DEPS = join(".claude", "deps.md");

const GHSA = /GHSA(?:-[a-z0-9]{4}){3}/g;

// The warnings a run allows: a crate no one keeps up or a release pulled.
// Any other kind (unsound, notice) is red as a vulnerability is, unless
// .cargo/audit.toml ignores its id.
const ALLOWED = new Set(["unmaintained", "yanked"]);

/**
 * The locks a settings value names, spaced words, in order.
 * @param {string | undefined} value
 * @returns {string[]}
 */
export const locks = (value) => (value ?? "").split(/\s+/).filter(Boolean);

/**
 * The vulnerabilities `cargo audit --json` reports, its RustSec id to its
 * crate, with the warnings of a kind not [`ALLOWED`] among them, and the
 * allowed warnings (unmaintained, yanked) as words.
 * @param {string} json
 */
export const crates = (json) => {
  const report = JSON.parse(json);
  if (!Array.isArray(report.vulnerabilities?.list)) {
    throw new Error("no vulnerabilities in its answer");
  }
  /** @type {Map<string, string>} */
  const found = new Map();
  for (const { advisory, package: crate } of report.vulnerabilities.list) {
    found.set(advisory.id, crate.name);
  }
  /** @type {string[]} */
  const warned = [];
  for (const [kind, list] of Object.entries(report.warnings ?? {})) {
    for (const { package: crate, advisory } of list) {
      if (!ALLOWED.has(kind)) {
        found.set(advisory?.id ?? `${kind} ${crate.name}`, crate.name);
        continue;
      }
      warned.push(
        `${kind} ${crate.name} ${crate.version}${advisory ? ` (${advisory.id})` : ""}`
      );
    }
  }
  return { found, warned };
};

/**
 * Each advisory `npm audit --json` reports, its GHSA id (or, without one,
 * its address or npm's number) to its package.
 * @param {string} json
 * @returns {Map<string, string>}
 */
export const reported = (json) => {
  const report = JSON.parse(json);
  if (report.error || !report.vulnerabilities) {
    throw new Error(
      report.error?.summary ?? "no vulnerabilities in its answer"
    );
  }
  /** @type {Map<string, string>} */
  const found = new Map();
  for (const vulnerability of Object.values(report.vulnerabilities)) {
    for (const via of vulnerability.via) {
      if (typeof via !== "object") continue;
      const id =
        String(via.url ?? "").match(GHSA)?.[0] ??
        via.url ??
        `npm ${via.source}`;
      found.set(id, via.name);
    }
  }
  return found;
};

/**
 * The GHSA ids under the list's "Accepted advisories", in its `### npm`
 * part alone: another kind's (Cargo, Gradle) are never npm's to report.
 * @param {string} markdown
 * @returns {Set<string>}
 */
export const accepted = (markdown) => {
  const section = markdown
    .split(/^## /m)
    .find((part) => part.startsWith("Accepted advisories"));
  if (section === undefined) {
    throw new Error(`no Accepted advisories section in ${DEPS}`);
  }
  const npm = section.split(/^### /m).find((part) => /^npm\b/.test(part));
  if (npm === undefined) {
    throw new Error(`no ### npm under Accepted advisories in ${DEPS}`);
  }
  return new Set(npm.match(GHSA) ?? []);
};

/**
 * The reported ones not accepted, the accepted ones still reported, and the
 * accepted ones npm no longer reports.
 * @param {Map<string, string>} found
 * @param {Set<string>} known
 */
export const verdict = (found, known) => ({
  fresh: [...found].filter(([id]) => !known.has(id)),
  kept: [...found].filter(([id]) => known.has(id)),
  gone: [...known].filter((id) => !found.has(id)),
});

/**
 * Each id with its crate or package, and the lock it was found in.
 * @param {[string, string][]} pairs
 * @param {string} [lock]
 */
export const named = (pairs, lock) =>
  pairs.map(([id, name]) => `${id} (${name})${lock ? ` in ${lock}` : ""}`);

/**
 * What a command that gave no report said: why, the first 300 bytes of its
 * answer and its errors, each line kept in the output.
 * @param {string} what
 * @param {unknown} error
 * @param {{ stdout: string, stderr: string }} said
 */
export const unanswered = (what, error, said) => {
  const lines = [
    `${what}: no answer: ${error instanceof Error ? error.message : String(error)}`,
  ];
  const began = Buffer.from(said.stdout).subarray(0, 300).toString();
  if (began.trim()) lines.push(`  its answer began: ${JSON.stringify(began)}`);
  for (const line of said.stderr.split("\n").filter((text) => text.trim())) {
    lines.push(`  ${line}`);
  }
  return lines;
};

/**
 * A command's answer in this folder, its output and its errors.
 * @param {string} root
 * @param {string} command
 * @param {string[]} args
 */
const answer = (root, command, args) => {
  const ran = spawnSync(command, args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  if (ran.error) throw ran.error;
  return { stdout: ran.stdout, stderr: ran.stderr };
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const root = process.cwd();
  /** @type {string[]} */
  const red = [];
  /** @type {string[]} */
  let gone = [];
  const audited = locks(process.env.CI_LOCKS);
  if (audited.length === 0) {
    console.log("cargo: no answer: no lock named (ci_locks)");
    red.push("no lock named");
  }
  for (const lock of audited) {
    let said = { stdout: "", stderr: "" };
    try {
      said = answer(root, "cargo", ["audit", "--json", "--file", lock]);
      const { found, warned } = crates(said.stdout);
      const ids = named([...found], lock);
      console.log(`${lock}: ${ids.join(", ") || "no vulnerability"}`);
      for (const warning of warned) console.log(`  allowed: ${warning}`);
      red.push(...ids);
    } catch (error) {
      for (const line of unanswered(lock, error, said)) console.log(line);
      red.push(`${lock} no answer`);
    }
  }
  if (process.env.CI_NPM) {
    let said = { stdout: "", stderr: "" };
    try {
      const known = accepted(readFileSync(join(root, DEPS), "utf8"));
      said = answer(root, "npm", ["audit", "--json"]);
      const found = verdict(reported(said.stdout), known);
      console.log(`npm: accepted ${named(found.kept).join(", ") || "none"}`);
      gone = found.gone;
      red.push(...named(found.fresh));
    } catch (error) {
      for (const line of unanswered("npm", error, said)) console.log(line);
      red.push("npm no answer");
    }
  }
  const ended =
    gone.length > 0
      ? `; no longer reported, out of ${DEPS}: ${gone.join(", ")}`
      : "";
  if (red.length > 0) {
    console.log(`red: ${red.join(", ")}${ended}`);
    process.exitCode = 1;
  } else {
    console.log(`green: accepted alone${ended}`);
  }
}
