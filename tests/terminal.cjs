const pty = require("node-pty");
const child = pty.spawn(process.argv[2], [], { cols: 80, rows: 24, useConpty: true });
let output = "";
let state = "start";
const deadline = setTimeout(() => {
  child.kill();
  throw Error("Timed out in ConPTY: " + state);
}, 30000);
child.onData(chunk => {
  output += chunk;
  if (state === "start" && output.includes("Applications") && output.includes("Quit")) {
    state = "pause";
    child.write(" ");
  } else if (state === "pause" && output.includes("PAUSED")) {
    state = "quit";
    child.write("q");
  }
});
child.onExit(({ exitCode }) => {
  clearTimeout(deadline);
  if (exitCode !== 0 || state !== "quit") throw Error("ConPTY exit: " + exitCode + " in " + state);
  console.log("Passed: interactive Tasks, pause and quit in ConPTY");
});
