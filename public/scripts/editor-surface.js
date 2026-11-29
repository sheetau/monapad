const svgNs = "http://www.w3.org/2000/svg";
const escapeRegExp = (value) => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
function createFoldIcon() {
  const svg = document.createElementNS(svgNs, "svg");
  const path = document.createElementNS(svgNs, "path");

  svg.setAttribute("viewBox", "0 0 8 13");
  svg.setAttribute("fill", "none");
  svg.setAttribute("aria-hidden", "true");
  path.setAttribute("d", "M1 12 7 6.5 1 1");
  path.setAttribute("stroke", "currentColor");
  path.setAttribute("stroke-width", "1.5");
  path.setAttribute("stroke-linecap", "round");
  path.setAttribute("stroke-linejoin", "round");
  svg.append(path);

  return svg;
}

function appendTextSegment(target, text, className = "") {
  if (!text) return;
  if (!className) {
    target.append(text);
    return;
  }

  const span = document.createElement("span");
  span.className = className;
  span.textContent = text;
  target.append(span);
}

function appendSelectionTarget(target, text, lineNumber, column) {
  const selection = document.createElement("span");
  const chars = [...text].map((char) => {
    const charSpan = document.createElement("span");
    charSpan.className = "editor-selection-char";
    charSpan.textContent = char;
    return charSpan;
  });

  selection.className = "editor-selection-target";
  selection.dataset.selectionText = text;
  selection.dataset.editorLine = String(lineNumber);
  selection.dataset.editorColumn = String(column);
  selection.append(...chars);
  target.append(selection);
  return { element: selection, chars };
}

function appendEditorText(target, line, state) {
  const prefix = line.text.match(/^(#{1,3}|-#|>|\d+\.|[-*+])(?=\s)/);
  let columnOffset = 0;
  if (prefix) {
    const marker = prefix[1];
    const faded = /^(?:#|-#|>)/.test(marker);
    appendTextSegment(target, marker, faded ? "editor-syntax-marker" : "editor-list-marker");
    columnOffset = marker.length;
  }
  const body = line.text.slice(columnOffset);
  let cursor = 0;
  body.replace(state.tokenPattern, (match, offset) => {
    appendTextSegment(target, body.slice(cursor, offset));
    if (state.selectionText.has(match)) {
      const selection = appendSelectionTarget(target, match, line.number, columnOffset + offset + 1);
      state.selectionTargets.push({ ...selection, line });
    } else {
      appendTextSegment(target, match, "editor-link");
    }
    cursor = offset + match.length;
    return match;
  });
  appendTextSegment(target, body.slice(cursor));
}

function appendAnimatedHeading(target, line) {
  const prefix = document.createElement("span");
  const text = document.createElement("span");

  prefix.className = "editor-heading-prefix editor-syntax-marker";
  text.className = "editor-heading-text";
  target.append(prefix, text);
  line.headingAnimation = {
    prefix,
    text,
    value: line.text.replace(/^#+\s*/, ""),
  };
  line.caretTarget = text;
}

function getLineMeta(text) {
  const headingMatch = text.match(/^(#{1,6})\s/);
  if (headingMatch) {
    return {
      headingLevel: headingMatch[1].length,
      textClass: `editor-h${headingMatch[1].length}`,
    };
  }
  if (text.startsWith("-# ")) return { textClass: "editor-muted" };
  if (text.startsWith("> ")) return { textClass: "editor-quote" };
  return {};
}

function createLines(source, padding) {
  const rawLines = [
    ...Array.from({ length: padding.before }, () => ({ text: "", padding: "before" })),
    ...source.split("\n").map((text) => ({ text })),
    ...Array.from({ length: padding.after }, () => ({ text: "", padding: "after" })),
  ];
  const lines = rawLines.map((line, index) => ({
    index,
    number: index + 1,
    ...line,
    ...getLineMeta(line.text),
  }));

  lines.forEach((line, index) => {
    if (!line.headingLevel) return;

    const nextHeadingIndex = lines.findIndex(
      (candidate, candidateIndex) =>
        candidateIndex > index && candidate.headingLevel && candidate.headingLevel <= line.headingLevel,
    );
    let endIndex = nextHeadingIndex === -1 ? lines.length - 1 : nextHeadingIndex - 1;
    while (endIndex > index && !lines[endIndex].text.trim()) endIndex -= 1;
    line.foldRange = { start: index + 1, end: endIndex };
  });

  return lines;
}

function renderMinimap(lines) {
  const minimap = document.createElement("div");
  minimap.className = "editor-minimap";
  minimap.setAttribute("aria-hidden", "true");

  minimap.append(
    ...lines.map((line) => {
      const previewLine = document.createElement("div");
      const textLength = line.text.trim().length;
      const width = textLength ? Math.min(100, Math.max(14, textLength * 1.2)) : 0;

      previewLine.className = "editor-minimap-line";
      previewLine.style.width = `${width}%`;
      previewLine.classList.toggle("is-empty", !textLength);
      previewLine.classList.toggle("is-h1", line.headingLevel === 1);
      previewLine.classList.toggle("is-h2", line.headingLevel > 1);
      previewLine.classList.toggle("is-muted", line.textClass === "editor-muted");
      return previewLine;
    }),
  );

  return minimap;
}

export function renderEditor(container, {
  source,
  selectionText = [],
  padding = { before: 0, after: 0 },
  animateTitle = false,
  interactive = false,
}) {
  const lines = createLines(source, padding);
  const tokens = ["https?://[^\\s,]+", ...selectionText.map(escapeRegExp)];
  const state = {
    lines,
    selectionTargets: [],
    selectionText: new Set(selectionText),
    tokenPattern: new RegExp(tokens.join("|"), "g"),
    gutterRows: [],
    contentRows: [],
  };
  const gutterColumn = document.createElement("div");
  const contentColumn = document.createElement("div");

  gutterColumn.className = "editor-gutter";
  contentColumn.className = "editor-content";

  lines.forEach((line) => {
    const gutterRow = document.createElement("div");
    const contentRow = document.createElement("div");
    const lineNumber = document.createElement("span");
    const foldSlot = document.createElement("span");

    gutterRow.className = "editor-gutter-line";
    contentRow.className = `editor-content-line editor-text${line.textClass ? ` ${line.textClass}` : ""}`;
    if (animateTitle && line.headingLevel === 1) contentRow.classList.remove("editor-h1");
    gutterRow.dataset.editorLine = String(line.number);
    contentRow.dataset.editorLine = String(line.number);
    contentRow.dataset.editorText = line.text;
    if (line.padding) {
      gutterRow.dataset.editorPadding = line.padding;
      contentRow.dataset.editorPadding = line.padding;
    }
    if (!line.text.trim()) {
      gutterRow.dataset.editorEmpty = "true";
      contentRow.dataset.editorEmpty = "true";
    }

    lineNumber.className = "editor-line-number";
    lineNumber.textContent = String(line.number);
    foldSlot.className = "editor-fold-slot";
    line.gutterRow = gutterRow;
    line.contentRow = contentRow;

    if (line.headingLevel) {
      const button = document.createElement(interactive ? "button" : "span");
      gutterRow.dataset.editorHeading = String(line.headingLevel);
      contentRow.dataset.editorHeading = String(line.headingLevel);
      button.className = "editor-fold-button";
      if (interactive) {
        button.type = "button";
        button.setAttribute("aria-label", `Fold ${line.text.replace(/^#+\s*/, "")}`);
        button.setAttribute("aria-expanded", "true");
      }
      button.append(createFoldIcon());
      foldSlot.append(button);
      line.foldButton = button;
      if (animateTitle && line.headingLevel === 1) {
        button.disabled = true;
        gutterRow.classList.add("is-fold-disabled");
      }
    }

    if (animateTitle && line.headingLevel === 1) {
      appendAnimatedHeading(contentRow, line);
    } else {
      appendEditorText(contentRow, line, state);
    }
    gutterRow.append(lineNumber, foldSlot);
    gutterColumn.append(gutterRow);
    contentColumn.append(contentRow);
    state.gutterRows.push(gutterRow);
    state.contentRows.push(contentRow);
  });

  container.style.setProperty("--editor-rows", lines.length);
  container.replaceChildren(gutterColumn, contentColumn);
  container.closest(".editor-canvas")?.querySelector(".editor-minimap")?.remove();
  container.closest(".editor-canvas")?.append(renderMinimap(lines));
  state.gutter = gutterColumn;
  return state;
}

export function setActiveLines(state, lines) {
  const next = new Set(lines);
  for (const line of state.lines) {
    line.gutterRow.classList.toggle("is-active", next.has(line));
    line.contentRow.classList.toggle("is-active", next.has(line));
  }
}

export function updateFoldVisibility(lines) {
  const hiddenLineIndexes = new Set();

  lines.forEach((line) => {
    if (!line.foldRange || !line.contentRow.classList.contains("is-folded")) return;
    for (let index = line.foldRange.start; index <= line.foldRange.end; index += 1) hiddenLineIndexes.add(index);
  });
  lines.forEach((line) => {
    const shouldHide = hiddenLineIndexes.has(line.index);
    line.gutterRow.classList.toggle("is-hidden", shouldHide);
    line.contentRow.classList.toggle("is-hidden", shouldHide);
  });
}
