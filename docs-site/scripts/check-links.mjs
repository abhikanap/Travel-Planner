// Link check for the documentation (run after `npm run build`):
//  1. Source Markdown (README.md, Ideation.md, progress.md, docs/*.md): every relative link and image
//     resolves to an existing repository file, and no page contains an absolute local path.
//  2. Built site (dist/): every internal href resolves to a generated page or asset, and every
//     #fragment matches an id on the target page.
//  3. Every documentation page appears in the site navigation.
// Exit 1 on any problem.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SITE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(SITE, "..");
const DIST = path.join(SITE, "dist");
const problems = [];

const sources = ["README.md", "Ideation.md", "progress.md",
  ...fs.readdirSync(path.join(ROOT, "docs")).filter((f) => f.endsWith(".md")).map((f) => `docs/${f}`)];

// ---- 1. source links
let sourceLinks = 0;
for (const rel of sources) {
  const file = path.join(ROOT, rel);
  const text = fs.readFileSync(file, "utf8");
  if (/\/Users\/|\/home\/[a-z]/.test(text)) problems.push(`${rel}: contains an absolute local path`);
  const body = text.replace(/```[\s\S]*?```/g, "").replace(/`[^`\n]*`/g, "");
  for (const m of body.matchAll(/!?\[[^\]]*\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g)) {
    const url = m[1];
    if (/^([a-z][\w+.-]*:|#)/i.test(url)) continue;
    if (url.startsWith("/")) { problems.push(`${rel}: root-absolute link ${url} (use a repo-relative path)`); continue; }
    sourceLinks++;
    const target = path.resolve(path.dirname(file), decodeURI(url.split("#")[0]));
    if (!target.startsWith(ROOT)) problems.push(`${rel}: link leaves the repository: ${url}`);
    else if (!fs.existsSync(target)) problems.push(`${rel}: missing target ${url}`);
  }
}

// ---- 2. built site
if (!fs.existsSync(DIST)) {
  problems.push("dist/ not found: run `npm run build` first");
} else {
  const pages = [];
  (function walk(dir) {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.name.endsWith(".html")) pages.push(p);
    }
  })(DIST);
  const ids = new Map();
  const idsOf = (file) => {
    if (!ids.has(file)) ids.set(file, new Set([...fs.readFileSync(file, "utf8").matchAll(/\sid="([^"]+)"/g)].map((m) => m[1])));
    return ids.get(file);
  };
  const pageFor = (route) => {
    const clean = decodeURI(route);
    const candidates = [path.join(DIST, clean), path.join(DIST, clean, "index.html")];
    return candidates.find((c) => fs.existsSync(c) && fs.statSync(c).isFile());
  };
  let siteLinks = 0;
  for (const page of pages) {
    const html = fs.readFileSync(page, "utf8");
    const from = "/" + path.relative(DIST, page).split(path.sep).join("/");
    for (const m of html.matchAll(/\s(?:href|src)="([^"]+)"/g)) {
      const url = m[1];
      if (/^([a-z][\w+.-]*:|\/\/)/i.test(url)) continue;
      siteLinks++;
      const [route, fragment] = url.split("#");
      const target = route === "" ? page : pageFor(route.startsWith("/") ? route : path.posix.join(path.posix.dirname(from), route));
      if (!target) { problems.push(`site ${from}: broken link ${url}`); continue; }
      if (fragment && target.endsWith(".html") && !idsOf(target).has(decodeURIComponent(fragment)))
        problems.push(`site ${from}: missing anchor #${fragment} on ${route || "same page"}`);
    }
  }
  // ---- 3. navigation covers every page
  const index = path.join(DIST, "index.html");
  if (fs.existsSync(index)) {
    const nav = (fs.readFileSync(index, "utf8").match(/<nav[\s\S]*?<\/nav>/) ?? [""])[0];
    const want = sources.map((rel) => rel === "README.md" ? "/" : "/" + path.basename(rel, ".md").toLowerCase() + "/");
    for (const route of want) if (!nav.includes(`href="${route}"`)) problems.push(`navigation is missing ${route}`);
  }
  console.log(`checked ${sourceLinks} source links in ${sources.length} files and ${siteLinks} links in ${pages.length} built pages`);
}

if (problems.length) {
  console.error(problems.map((p) => "  - " + p).join("\n"));
  console.error(`${problems.length} problem(s)`);
  process.exit(1);
}
console.log("all links resolve; every page is in the navigation");
