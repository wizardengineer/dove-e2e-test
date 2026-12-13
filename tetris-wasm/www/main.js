import("./pkg/tetris_wasm.js")
  .then(({ default: init }) => init())
  .catch((error) => {
    console.error(error);
    const note = document.createElement("pre");
    note.className = "error";
    note.textContent = `Could not start the game. Run ./build.sh first, then reload.\n\n${error}`;
    document.body.append(note);
  });
