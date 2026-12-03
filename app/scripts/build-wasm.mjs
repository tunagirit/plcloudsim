// Builds the PLCloudSim WebAssembly module (crates/wasm) into src/pkg.
// Needs Rust with the wasm32-unknown-unknown target and wasm-bindgen-cli in
// the same version as the wasm-bindgen crate (see Cargo.lock).

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const app = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const root = resolve(app, "..");

function run(cmd, args) {
  console.log(`$ ${cmd} ${args.join(" ")}`);
  execFileSync(cmd, args, { cwd: root, stdio: "inherit" });
}

const lock = readFileSync(join(root, "Cargo.lock"), "utf8");
const wanted = /name = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock)?.[1];
let installed = "";
try {
  installed = execFileSync("wasm-bindgen", ["--version"], { encoding: "utf8" }).trim().split(" ")[1];
} catch {
  console.error(`❌ wasm-bindgen not found. Install it with:\n   cargo install wasm-bindgen-cli --version ${wanted}`);
  process.exit(1);
}
if (wanted && installed !== wanted) {
  console.error(`❌ wasm-bindgen ${installed} is installed, ${wanted} is needed:\n   cargo install wasm-bindgen-cli --version ${wanted} --force`);
  process.exit(1);
}

run("cargo", ["build", "-p", "plcloudsim-wasm", "--target", "wasm32-unknown-unknown", "--release"]);
run("wasm-bindgen", [
  "--target", "web",
  "--out-dir", join(app, "src", "pkg"),
  join(root, "target", "wasm32-unknown-unknown", "release", "plcloudsim_wasm.wasm"),
]);
console.log("✅ src/pkg is ready");
