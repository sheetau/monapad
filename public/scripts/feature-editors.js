import { renderEditor, setActiveLines, updateFoldVisibility } from "./editor-surface.js";

function initLanguageEditor(container) {
  const source = `# Field recordings

## North pier
Check the wind cover.
Point the mic out to sea.
Wait for the ferry to pass.

## Old station
Rain rings on the iron roof. The ticket clock has stopped.
Even the rain keeps time here.
-# 18:40 in the waiting room

## On the way home
A crossing bell in the distance.
Its last note hangs in the air after the gate lifts.

## Listening back
On headphones, two footsteps emerge behind the rain.

### Tomorrow’s take
Return for the first train and listen from the platform.`.split("\n");

  // Prefix edits accumulate until the loop restarts.
  const frames = [
    { line: 2, hold: 1400 },
    { line: 3, prefix: "1", hold: 150 },
    { line: 3, prefix: "1.", hold: 150 },
    { line: 3, prefix: "1. ", hold: 800 },
    { line: 4, prefix: "2.", hold: 200 },
    { line: 4, prefix: "2. ", hold: 850 },
    { line: 5, prefix: "-", hold: 200 },
    { line: 5, prefix: "-#", hold: 200 },
    { line: 5, prefix: "-# ", hold: 1800 },
    { line: 2, folded: true, hold: 900 },
    { line: 7, folded: true, hold: 1100 },
    { line: 9, folded: true, prefix: ">", hold: 200 },
    { line: 9, folded: true, prefix: "> ", hold: 2200 },
  ];
  const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");
  let index = 0;
  let visible = false;
  let timer;

  function paint() {
    const lines = [...source];
    for (const { line, prefix } of frames.slice(0, index + 1)) {
      if (prefix) lines[line] = prefix + source[line];
    }
    const frame = frames[index];
    const state = renderEditor(container, { source: lines.join("\n") });
    state.gutter.classList.add("is-fold-hover");
    if (frame.folded) {
      const heading = state.lines[2];
      heading.gutterRow.classList.add("is-folded");
      heading.contentRow.classList.add("is-folded");
      updateFoldVisibility(state.lines);
    }
    const line = state.lines[frame.line];
    setActiveLines(state, [line]);
    const caret = document.createElement("span");
    caret.className = "caret-slot";
    if (frame.prefix) {
      const text = line.contentRow.lastChild;
      line.contentRow.insertBefore(caret, text.splitText(text.length - source[frame.line].length));
    } else {
      line.contentRow.append(caret);
    }
  }

  function schedule() {
    clearTimeout(timer);
    container.classList.toggle("is-caret-blinking", visible && !document.hidden && !reducedMotion.matches && frames[index].hold >= 800);
    if (reducedMotion.matches) {
      index = frames.findIndex(frame => frame.prefix === "-# ");
      paint();
    } else if (visible && !document.hidden) {
      timer = setTimeout(() => {
        index = (index + 1) % frames.length;
        paint();
        schedule();
      }, frames[index].hold);
    }
  }

  paint();
  const observer = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    schedule();
  });
  observer.observe(container.parentElement);
  document.addEventListener("visibilitychange", schedule);
  reducedMotion.addEventListener("change", schedule);
}

function initShortcutEditors() {
  const search = renderEditor(document.querySelector("[data-search-editor]"), {
    source: `## Harbour log

The lighthouse lamp came on at dusk.
From the lighthouse steps we watched the last ferry leave.
Beyond the bay, a second lighthouse answered.

-# Dusk, looking west from the pier.

## The return crossing
We took the last boat home.`,
    selectionText: ["lighthouse"],
  });
  for (const [index, target] of search.selectionTargets.entries()) {
    target.element.classList.add(index === 0 ? "search-current-match" : "search-match");
  }
  setActiveLines(search, [search.selectionTargets[0].line]);

  const cursors = renderEditor(document.querySelector("[data-cursor-editor]"), {
    source: `## Field recordings

1. Record the waves against the pier.
2. Record the wind in the rigging.
3. Record the bell on the last ferry.

-# North pier, just after dusk.

## Listening back
The first take still has the quietest water.`,
    selectionText: ["waves", "wind", "bell"],
  });
  for (const target of cursors.selectionTargets) {
    target.chars.forEach(char => char.classList.add("is-selected"));
    const caret = document.createElement("span");
    caret.className = "caret-slot";
    target.element.append(caret);
  }
  setActiveLines(cursors, cursors.selectionTargets.map(target => target.line));

  const outlineCode = document.querySelector("[data-outline-editor]");
  const outline = renderEditor(outlineCode, {
    source: "# Studio Journal\n\n## Recording Session\nThe piano in the north room\nhad drifted out of tune.\n\n## Composition Notes\nTry a quieter ending.\n\n## Session Archive",
  });
  const results = document.querySelector("[data-outline-results]");
  const headings = outline.lines.filter(line => line.headingLevel);
  for (const line of headings) {
    const item = document.createElement("div");
    item.className = "command-label outline-result";
    const label = document.createElement("span");
    label.className = line.textClass;
    label.append(...line.contentRow.cloneNode(true).childNodes);
    item.append(label);
    if (line === headings[1]) {
      item.classList.add("active");
      setActiveLines(outline, [line]);
      outlineCode.parentElement.scrollTop = line.contentRow.offsetTop;
    }
    results.append(item);
  }
}

initLanguageEditor(document.querySelector("[data-language-editor]"));
initShortcutEditors();

function initThemePreview() {
  const editor = document.querySelector("[data-theme-editor]");
  const preview = editor.closest(".theme-window");
  const buttons = [...document.querySelectorAll(".theme-button")];
  const phone = matchMedia("(max-width: 480px)");
  function renderNotes() {
    const continuation = phone.matches ? "" : " Revisiting old notes at this hour often reveals details that felt insignificant during the day but suddenly seem worth preserving.";
    const source = `# Evening Notes

## Desk Routine

The room grows quieter after midnight, especially once the rain starts against the window and the sound of traffic fades into the background.${continuation}

1. Finish the draft.
2. Organize scattered notes.
3. Back up everything before sleep.

-# Reminder: unfinished thoughts are easier to lose than files.`;
    const state = renderEditor(editor, { source });
    const title = state.lines[0];
    setActiveLines(state, [title]);
    const caret = document.createElement("span");
    caret.className = "caret-slot";
    title.contentRow.append(caret);
  }
  renderNotes();
  phone.addEventListener("change", renderNotes);

  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  let index = 0;
  let hovered = null;
  let focused = null;
  let visible = false;
  let timer;
  function update() {
    clearTimeout(timer);
    const button = hovered ?? focused ?? buttons[index];
    preview.dataset.theme = button.dataset.theme;
    buttons.forEach(item => item.setAttribute("aria-current", String(item === button)));
    if (visible && !document.hidden && !reduced.matches && !hovered && !focused) {
      timer = setTimeout(() => {
        index = (index + 1) % buttons.length;
        update();
      }, 3600);
    }
  }
  for (const button of buttons) {
    button.addEventListener("pointerenter", event => {
      if (event.pointerType === "touch") return;
      hovered = button;
      update();
    });
    button.addEventListener("pointerleave", () => {
      hovered = null;
      update();
    });
    button.addEventListener("focus", () => {
      focused = button.matches(":focus-visible") ? button : null;
      update();
    });
    button.addEventListener("blur", () => {
      focused = null;
      update();
    });
    button.addEventListener("click", () => {
      if (!hovered && !focused) {
        index = buttons.indexOf(button);
        update();
      }
    });
  }
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    update();
  }).observe(preview);
  document.addEventListener("visibilitychange", update);
  reduced.addEventListener("change", update);
}
initThemePreview();
