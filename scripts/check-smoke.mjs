// CI gate for `RUDEX_BENCH=smoke`: functional checks fail the job, numbers go to the job summary.
// Thresholds are generous on purpose: shared runners are too noisy for tight (10 %) performance budgets.
// Usage: node scripts/check-smoke.mjs report.json <max-startup-ms>
import { appendFileSync, readFileSync } from "node:fs";

const [file, maxStartup = "1500"] = process.argv.slice(2);
const text = readFileSync(file, "utf8").trim();
const failures = [];
let report;
try {
  report = JSON.parse(text.split("\n").at(-1) ?? "");
} catch {
  failures.push(`no JSON report (the app did not finish the smoke run):\n${text.slice(-2000)}`);
}

if (report) {
  if (report.pageErrors?.length) failures.push(`page errors: ${report.pageErrors.join(" | ")}`);
  if (report.webglLossFallbackOk === false) failures.push("WebGL context loss did not fall back to the DOM renderer");
  if (report.ai?.error) failures.push(`AI usage pipeline: ${report.ai.error}`);
  if (!(report.startupFirstOutputPaintedMs <= Number(maxStartup)))
    failures.push(`startup ${report.startupFirstOutputPaintedMs} ms > ${maxStartup} ms budget`);
  if (!(report.keyEchoMs?.n > 0)) failures.push("no key echo samples");
  if (report.a11yViolations?.length)
    failures.push(`accessibility (axe, serious/critical): ${report.a11yViolations.map((v) => `${v.id} ×${v.nodes} at ${v.target}`).join(" | ")}`);

  const summary = [
    "| metric | value |",
    "|---|---|",
    `| renderer | ${report.renderer} |`,
    `| startup (first output painted) | ${report.startupFirstOutputPaintedMs} ms (budget ${maxStartup}) |`,
    `| key echo p50 / p95 | ${report.keyEchoMs?.p50} / ${report.keyEchoMs?.p95} ms |`,
    `| WebGL fallback | ${report.webglLossFallbackOk ?? "n/a (no WebGL)"} |`,
    `| AI records | ${report.ai?.records ?? report.ai?.error} |`,
    `| a11y violations (serious/critical) | ${report.a11yViolations?.length ?? "n/a"} |`,
  ].join("\n");
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `### Smoke: ${report.userAgent}\n\n${summary}\n`);
  console.log(summary);
}

if (failures.length) {
  console.error(`\nSMOKE FAILED:\n- ${failures.join("\n- ")}`);
  process.exit(1);
}
