import path from "node:path";
import { fileURLToPath } from "node:url";
import { unified } from "@astrojs/markdown-remark";
import { defineConfig } from "astro/config";

// The repository root (docs-site/..). The site renders README.md, Ideation.md, progress.md and docs/*.md.
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
// Where links to other repository files (code, evidence) point on the built site. Override with
// DOCS_REPO_URL (for a fork); set it to an empty string to render such links as plain text.
const REPO_URL = (process.env.DOCS_REPO_URL ?? "https://github.com/abhikanap/Travel-Planner/blob/main").replace(/\/+$/, "");

/** Site route for a repository file, or null when the file is not a page of this site. */
export function routeFor(rel) {
  if (rel === "README.md") return "/";
  if (rel === "Ideation.md") return "/ideation/";
  if (rel === "progress.md") return "/progress/";
  const m = rel.match(/^docs\/([^/]+)\.md$/);
  return m ? `/${m[1]}/` : null;
}

// Keep links usable both on GitHub (repo-relative) and on the published site (routes).
function repoLinks() {
  return (tree, file) => {
    const source = file?.path ? path.dirname(file.path) : ROOT;
    function visit(node) {
      const children = node.children ?? [];
      for (let i = 0; i < children.length; i++) {
        const child = children[i];
        if (child.type === "link" && !/^([a-z][\w+.-]*:|#|\/)/i.test(child.url)) {
          const [target, fragment] = child.url.split("#");
          const rel = path.relative(ROOT, path.resolve(source, decodeURI(target))).split(path.sep).join("/");
          const route = routeFor(rel);
          if (route) {
            child.url = route + (fragment ? "#" + fragment : "");
          } else if (REPO_URL && !rel.startsWith("..")) {
            child.url = `${REPO_URL}/${rel}` + (fragment ? "#" + fragment : "");
          } else {
            // Not a site page and no repository URL configured: keep the text, drop the dead link.
            children.splice(i, 1, ...child.children);
            i += child.children.length - 1;
            continue;
          }
        }
        visit(child);
      }
    }
    visit(tree);
  };
}

export default defineConfig({
  output: "static",
  markdown: { processor: unified({ remarkPlugins: [repoLinks] }), syntaxHighlight: false },
  vite: { server: { fs: { allow: [".."] } } },
});
