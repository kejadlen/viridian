import { builtinModules } from "node:module";
import esbuild from "esbuild";

// Obsidian supplies these at runtime, so the bundle must share its copies.
const external = [
  "obsidian",
  "electron",
  "@codemirror/*",
  "@lezer/*",
  ...builtinModules,
];

await esbuild.build({
  entryPoints: ["src/main.ts"],
  bundle: true,
  external,
  format: "cjs",
  target: "es2022",
  outfile: "main.js",
  logLevel: "info",
});
