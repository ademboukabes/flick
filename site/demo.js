// Lets visitors try the two main keys of Flick on six pictures.
const demo = document.querySelector(".demo");
const stage = demo.querySelector(".stage");
const result = demo.querySelector(".result");
const output = demo.querySelector("output");
const photos = [...stage.querySelectorAll("img")];
const decisions = [];

function show() {
  photos.forEach((photo, index) => {
    const decision = decisions[index];
    photo.className = decision === "reject" ? "away" : decision === "keep" ? "up" : "";
    // The next photo waits below the current one, ready to appear.
    photo.style.zIndex = photos.length - index;
    photo.hidden = index > decisions.length + 1;
  });
  const isOver = decisions.length === photos.length;
  result.hidden = !isOver;
  result.style.zIndex = photos.length + 1;
  output.value = `${Math.min(decisions.length + 1, photos.length)} / ${photos.length}`;
  if (isOver) {
    const rejected = decisions.filter((decision) => decision === "reject").length;
    const title = result.querySelector(".title");
    title.textContent = title.dataset.text
      .replace("{kept}", photos.length - rejected)
      .replace("{rejected}", rejected);
  }
}

const actions = {
  keep: () => decisions.length < photos.length && decisions.push("keep"),
  reject: () => decisions.length < photos.length && decisions.push("reject"),
  undo: () => decisions.pop(),
  restart: () => { decisions.length = 0; },
};

demo.addEventListener("click", ({ target }) => {
  const action = target.closest("[data-action]")?.dataset.action;
  if (action) {
    actions[action]();
    show();
  }
});

function isDemoVisible() {
  const { top, bottom } = stage.getBoundingClientRect();
  return top < innerHeight * 0.75 && bottom > innerHeight * 0.25;
}

addEventListener("keydown", (event) => {
  if (event.repeat || event.altKey || !isDemoVisible()) return;
  const isUndo = (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z";
  if (!isUndo && (event.ctrlKey || event.metaKey)) return;
  // Space keeps its usual meaning on a focused button or link, and once the demo is over.
  const isFree = !event.target.closest("a, button") && decisions.length < photos.length;
  const action = isUndo ? "undo" : event.key === " " && isFree ? "keep" : event.key.toLowerCase() === "x" ? "reject" : null;
  if (action) {
    event.preventDefault();
    actions[action]();
    show();
  }
});

show();
