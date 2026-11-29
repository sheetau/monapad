import { renderEditor, setActiveLines, updateFoldVisibility } from "./editor-surface.js";

(() => {
  const editorConfig = {
    source: `# Studio Journal

## Recording Session

The piano in the north room had drifted slightly out of tune during the winter, creating a faint resonance that lingered beneath every chord. While reviewing older compositions, several arrangements unexpectedly aligned with notes preserved in https://en.wikipedia.org/wiki/Fugue, despite having been written years apart under entirely different circumstances.

1. Archive unused takes separately.
2. Label revisions immediately after recording.
3. Export backups before closing the session.

-# Reminder: unfinished versions often contain the strongest ideas.

> “Music expresses that which cannot be put into words.”

## Composition Notes

Most revisions involved removing unnecessary layers rather than adding new material. As the arrangement became simpler, smaller imperfections became easier to notice, particularly the subtle timing inconsistencies between repeated phrases near the ending section.

## Session Archive

      One discarded recording captured several minutes of room ambience after the performance had supposedly ended. In the background, faint page-turning sounds could be heard at irregular intervals, despite the studio being completely empty at the time of recording.`,
    padding: { before: 1, after: 5 },
    selectionText: [
      "drifted slightly out of tune",
      "Export backups before closing the session",
      "subtle timing inconsistencies",
    ],
    timing: {
      initialHold: 1600,
      foldStep: 720,
      longHold: 2500,
      headingChar: 72,
      selectChar: 24,
      selectionGap: 420,
      finalSelectionGap: 240,
      cycleGap: 1700,
    },
  };

  function createCaret(editorCode) {
    const caret = document.createElement("span");
    caret.className = "editor-caret";
    caret.setAttribute("aria-hidden", "true");
    editorCode.append(caret);
    return caret;
  }

  function setCaretPosition(caret, editorCode, rect, align = "end") {
    const editorRect = editorCode.getBoundingClientRect();
    caret.style.left = `${(align === "start" ? rect.left : rect.right) - editorRect.left}px`;
    caret.style.top = `${rect.top - editorRect.top}px`;
    caret.classList.add("is-visible");
  }

  function getLastTextNode(node) {
    if (node.nodeType === Node.TEXT_NODE) return node;

    for (let index = node.childNodes.length - 1; index >= 0; index -= 1) {
      const textNode = getLastTextNode(node.childNodes[index]);
      if (textNode) return textNode;
    }
    return null;
  }

  function getTextEndRect(line) {
    const target = line.caretTarget ?? line.contentRow;
    const textNode = getLastTextNode(target);
    if (!textNode) return line.contentRow.getBoundingClientRect();

    const range = document.createRange();
    range.setStart(textNode, textNode.textContent.length);
    range.setEnd(textNode, textNode.textContent.length);
    let rect = range.getClientRects()[0] ?? range.getBoundingClientRect();
    range.detach();

    if (!rect.width && !rect.height) {
      const fallbackRange = document.createRange();
      fallbackRange.setStart(textNode, Math.max(0, textNode.textContent.length - 1));
      fallbackRange.setEnd(textNode, textNode.textContent.length);
      rect = fallbackRange.getBoundingClientRect();
      fallbackRange.detach();
    }

    return rect.width || rect.height ? rect : line.contentRow.getBoundingClientRect();
  }

  function initEditorMockup() {
    const editorCode = document.querySelector("[data-editor-code]");
    if (!editorCode) return;

    const state = Object.assign(renderEditor(editorCode, { ...editorConfig, interactive: true, animateTitle: true }), {
      manualFoldLineIndexes: new Set(),
      foldAnimationStopped: false,
      headingAnimationDone: false,
      resizeFrame: 0,
      caretSyncFrame: 0,
    });
    const scroller = editorCode.closest(".editor-canvas-scroller");
    const scrollbar = document.createElement("div");
    const thumb = document.createElement("div");
    scrollbar.className = "editor-scrollbar";
    scrollbar.setAttribute("aria-hidden", "true");
    thumb.className = "editor-scrollbar-thumb";
    scrollbar.append(thumb);
    scroller.parentElement.append(scrollbar);

    // Hidden overflow leaves wheel and touch gestures to the page.
    // Only dragging this thumb changes the demo's scroll position.
    const syncScrollbar = () => {
      const viewport = scroller.clientHeight;
      const content = scroller.scrollHeight;
      const maxScroll = Math.max(0, content - viewport);
      const thumbHeight = Math.min(viewport, Math.max(32, viewport * viewport / content));
      scrollbar.hidden = maxScroll === 0;
      thumb.style.height = `${thumbHeight}px`;
      thumb.style.transform = `translateY(${maxScroll ? scroller.scrollTop / maxScroll * (viewport - thumbHeight) : 0}px)`;
    };
    let drag = null;
    thumb.addEventListener("pointerdown", (event) => {
      if (event.button !== 0 || drag) return;
      event.preventDefault();
      thumb.setPointerCapture(event.pointerId);
      drag = { pointerId: event.pointerId, y: event.clientY, scrollTop: scroller.scrollTop };
      thumb.classList.add("is-dragging");
    });
    thumb.addEventListener("pointermove", (event) => {
      if (drag?.pointerId !== event.pointerId) return;
      const travel = scroller.clientHeight - thumb.offsetHeight;
      const maxScroll = scroller.scrollHeight - scroller.clientHeight;
      if (travel > 0) scroller.scrollTop = drag.scrollTop + (event.clientY - drag.y) * maxScroll / travel;
    });
    const endDrag = (event) => {
      if (drag?.pointerId !== event.pointerId) return;
      drag = null;
      thumb.classList.remove("is-dragging");
      if (thumb.hasPointerCapture(event.pointerId)) thumb.releasePointerCapture(event.pointerId);
    };
    thumb.addEventListener("pointerup", endDrag);
    thumb.addEventListener("pointercancel", endDrag);
    thumb.addEventListener("lostpointercapture", endDrag);
    scroller.addEventListener("scroll", syncScrollbar);
    const headingLine = state.lines.find((line) => line.headingLevel === 1);
    const carets = state.selectionTargets.map(() => createCaret(editorCode));
    const caretAnchors = new Map();
    const timing = editorConfig.timing;
    const tabTitle = editorCode.closest(".editor-mockup").querySelector("[data-editor-tab-title]");
    const japanese = document.documentElement.lang === "ja";
    const positionStatus = editorCode.closest(".editor-mockup").querySelector("[data-editor-position-status]");
    const h2Lines = state.lines.filter((line) => line.headingLevel === 2).slice(-2);

    window.monapadHeroEditor = state;

    const activityResolvers = new Set();
    let isEditorInView = false;
    let isDocumentVisible = !document.hidden;
    let shouldBlinkCarets = false;
    const isActive = () => isEditorInView && isDocumentVisible;
    const syncCaretBlinking = () => {
      editorCode.classList.toggle("is-caret-blinking", shouldBlinkCarets && isActive());
    };
    const notifyActivityChange = () => {
      activityResolvers.forEach((resolve) => resolve());
      activityResolvers.clear();
      syncCaretBlinking();
    };
    const waitForActivityChange = () => new Promise((resolve) => activityResolvers.add(resolve));
    const waitForActive = async () => {
      while (!isActive()) await waitForActivityChange();
    };
    const wait = async (ms) => {
      let remaining = ms;

      while (remaining > 0) {
        await waitForActive();
        const startedAt = performance.now();
        let timedOut = false;
        let timeoutId = 0;

        await Promise.race([
          new Promise(
            (resolve) =>
              (timeoutId = setTimeout(() => {
                timedOut = true;
                resolve();
              }, remaining)),
          ),
          waitForActivityChange(),
        ]);
        if (!timedOut) clearTimeout(timeoutId);

        remaining = timedOut ? 0 : remaining - (performance.now() - startedAt);
      }
    };
    const scheduleLayoutSync = () => {
      if (state.resizeFrame) return;
      state.resizeFrame = window.requestAnimationFrame(() => {
        state.resizeFrame = 0;
        state.lines.forEach((line) => {
          line.gutterRow.style.minHeight = `${line.contentRow.getBoundingClientRect().height}px`;
        });
        syncScrollbar();
        scheduleCaretSync();
      });
    };
    const scheduleCaretSync = () => {
      if (state.caretSyncFrame) return;
      state.caretSyncFrame = window.requestAnimationFrame(() => {
        state.caretSyncFrame = 0;
        syncCarets();
      });
    };
    const setCaretsBlinking = (shouldBlink, shouldReset = false) => {
      shouldBlinkCarets = shouldBlink;
      if (!shouldBlink) {
        editorCode.classList.remove("is-caret-blinking");
        return;
      }
      if (!isActive()) {
        editorCode.classList.remove("is-caret-blinking");
        return;
      }
      if (shouldReset) {
        editorCode.classList.remove("is-caret-blinking");
        editorCode.offsetHeight;
      }
      syncCaretBlinking();
    };
    const hideCaret = (caret) => caret.classList.remove("is-visible");
    const syncActiveLines = () => setActiveLines(state, Array.from(caretAnchors.values(), anchor => anchor.line));
    const hideUnusedCarets = (startIndex = 1) => {
      carets.slice(startIndex).forEach((caret) => {
        hideCaret(caret);
        caretAnchors.delete(caret);
      });
      syncActiveLines();
    };
    const moveAnchoredCaret = (caret, anchor) => {
      if (anchor.line?.contentRow.classList.contains("is-hidden")) {
        hideCaret(caret);
        return;
      }
      setCaretPosition(caret, editorCode, anchor.getRect(), anchor.align);
    };
    const setCaretAnchor = (index, anchor) => {
      const caret = carets[index];
      if (!caret) return;

      const changedLine = caretAnchors.get(caret)?.line !== anchor.line;
      caretAnchors.set(caret, anchor);
      if (changedLine) syncActiveLines();
      moveAnchoredCaret(caret, anchor);
    };
    const syncCarets = () => caretAnchors.forEach((anchor, caret) => moveAnchoredCaret(caret, anchor));
    const resetCaretsToHeading = () => {
      hideUnusedCarets(1);
      setCaretAnchor(0, {
        align: "end",
        line: headingLine,
        getRect: () => getTextEndRect(headingLine),
      });
    };
    const syncHeadingChrome = () => {
      const title = headingLine.contentRow.textContent;
      if (tabTitle) tabTitle.textContent = title || (japanese ? "無題" : "Untitled");
      if (positionStatus) positionStatus.textContent = `${headingLine.number}:${title.length + 1}`;
    };
    const setSelectionStatus = (activeTarget, count, selected, total) => {
      if (!positionStatus) return;
      const column = Number(activeTarget.element.dataset.editorColumn) + selected;
      const counts = [];
      if (count > 1) {
        counts.push(japanese ? `${count} 個の選択範囲` : `${count} selections`);
        counts.push(japanese ? `${count} 行` : `${count} lines`);
      }
      counts.push(japanese ? `${total} 文字` : `${total} character${total === 1 ? "" : "s"}`);
      positionStatus.textContent = `${activeTarget.line.number}:${column} (${counts.join(", ")})`;
    };
    const clearSelections = () =>
      state.selectionTargets.forEach((target) => target.chars.forEach((char) => char.classList.remove("is-selected")));
    const resetSelectionAnimation = () => {
      clearSelections();
      syncHeadingChrome();
      resetCaretsToHeading();
      setCaretsBlinking(true);
    };
    const runHeadingAnimation = async () => {
      const headingAnimation = headingLine?.headingAnimation;
      if (!headingAnimation || state.headingAnimationDone) return;

      headingAnimation.prefix.textContent = "";
      headingAnimation.text.textContent = "";
      headingLine.contentRow.classList.remove("editor-h1");
      resetCaretsToHeading();
      syncHeadingChrome();
      setCaretsBlinking(false);

      for (const char of headingAnimation.value) {
        headingAnimation.text.textContent += char;
        syncHeadingChrome();
        syncCarets();
        await wait(timing.headingChar);
      }

      setCaretsBlinking(true, true);
      await wait(timing.selectionGap);
      headingAnimation.prefix.textContent = "# ";
      syncHeadingChrome();
      headingLine.contentRow.classList.add("editor-h1");
      headingLine.gutterRow.classList.remove("is-fold-disabled");
      if (headingLine.foldButton) headingLine.foldButton.disabled = false;
      state.headingAnimationDone = true;
      syncCarets();
      scheduleLayoutSync();
    };
    const toggleFoldLine = (line, shouldFold) => {
      line.gutterRow.classList.toggle("is-folded", shouldFold);
      line.contentRow.classList.toggle("is-folded", shouldFold);
      line.foldButton?.setAttribute("aria-expanded", String(!shouldFold));
      updateFoldVisibility(state.lines);
      scheduleLayoutSync();
      syncCarets();
    };
    const isAllFoldsOpen = () => state.lines.every((line) => !line.contentRow.classList.contains("is-folded"));

    state.toggleFoldLine = toggleFoldLine;
    state.updateFoldVisibility = () => updateFoldVisibility(state.lines);
    state.syncGutterHeights = scheduleLayoutSync;
    state.syncCaretFoldVisibility = scheduleCaretSync;

    state.lines.forEach((line) => {
      line.foldButton?.addEventListener("click", () => {
        if (line.foldButton.disabled) return;
        state.foldAnimationStopped = true;
        state.manualFoldLineIndexes.add(line.index);
        toggleFoldLine(line, !line.contentRow.classList.contains("is-folded"));
      });
    });

    if (window.ResizeObserver) {
      const resizeObserver = new ResizeObserver(scheduleLayoutSync);
      resizeObserver.observe(scroller);
      state.lines.forEach((line) => resizeObserver.observe(line.contentRow));
      state.resizeObserver = resizeObserver;
    }
    if (window.IntersectionObserver) {
      const visibilityObserver = new IntersectionObserver(
        ([entry]) => {
          isEditorInView = entry.isIntersecting;
          notifyActivityChange();
        },
        { threshold: 0 },
      );
      visibilityObserver.observe(editorCode.closest(".editor-mockup") ?? editorCode);
      state.visibilityObserver = visibilityObserver;
    } else {
      isEditorInView = true;
    }
    document.addEventListener("visibilitychange", () => {
      isDocumentVisible = !document.hidden;
      notifyActivityChange();
    });

    async function runFoldAnimation() {
      if (state.foldAnimationStopped || h2Lines.length < 2) return false;

      const animatedFoldLines = [];
      const canContinue = () => !state.foldAnimationStopped;
      const cleanupAnimatedFolds = () => {
        animatedFoldLines.forEach((line) => {
          if (!state.manualFoldLineIndexes.has(line.index)) toggleFoldLine(line, false);
        });
      };
      const stopFoldAnimation = () => {
        cleanupAnimatedFolds();
        state.gutter.classList.remove("is-fold-hover");
        return false;
      };
      const foldAnimatedLine = (line) => {
        animatedFoldLines.push(line);
        toggleFoldLine(line, true);
      };

      state.manualFoldLineIndexes.clear();
      state.gutter.classList.add("is-fold-hover");
      await wait(timing.foldStep);
      if (!canContinue()) return stopFoldAnimation();

      foldAnimatedLine(h2Lines[0]);
      await wait(timing.foldStep);
      if (!canContinue()) return stopFoldAnimation();

      foldAnimatedLine(h2Lines[1]);
      await wait(timing.longHold);
      if (!canContinue()) return stopFoldAnimation();

      cleanupAnimatedFolds();
      state.gutter.classList.remove("is-fold-hover");
      resetSelectionAnimation();
      return true;
    }

    async function runSelectionAnimation() {
      await (document.fonts?.ready ?? Promise.resolve());
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      const sampleRect = state.selectionTargets[0]?.chars[0]?.getBoundingClientRect();
      if (sampleRect) editorCode.style.setProperty("--editor-caret-height", `${sampleRect.height}px`);

      await runHeadingAnimation();
      resetSelectionAnimation();
      setCaretsBlinking(true, true);
      await wait(timing.initialHold);

      while (true) {
        let totalSelected = 0;
        for (const [targetIndex, target] of state.selectionTargets.entries()) {
          hideUnusedCarets(targetIndex + 1);
          setCaretsBlinking(false);
          setCaretAnchor(targetIndex, {
            align: "start",
            line: target.line,
            getRect: () => target.chars[0].getBoundingClientRect(),
          });

          for (const [index, char] of target.chars.entries()) {
            char.classList.add("is-selected");
            setCaretAnchor(targetIndex, {
              align: "end",
              line: target.line,
              getRect: () => char.getBoundingClientRect(),
            });
            totalSelected += 1;
            setSelectionStatus(target, targetIndex + 1, index + 1, totalSelected);
            await wait(timing.selectChar);
          }

          setCaretsBlinking(true, true);
          const isLastTarget = targetIndex === state.selectionTargets.length - 1;
          await wait(
            isLastTarget
              ? state.foldAnimationStopped
                ? timing.longHold
                : timing.finalSelectionGap
              : timing.selectionGap,
          );
        }

        if (state.foldAnimationStopped) {
          resetSelectionAnimation();
          if (isAllFoldsOpen()) state.foldAnimationStopped = false;
        } else {
          const foldCompleted = await runFoldAnimation();
          if (!foldCompleted) {
            await wait(timing.longHold);
            resetSelectionAnimation();
            if (isAllFoldsOpen()) state.foldAnimationStopped = false;
          }
        }
        await wait(timing.cycleGap);
      }
    }

    scheduleLayoutSync();
    notifyActivityChange();
    runSelectionAnimation();
  }

  const initWhenReady = () => {
    initEditorMockup();
  };
  if (document.readyState === "complete") {
    initWhenReady();
  } else {
    window.addEventListener("load", initWhenReady, { once: true });
  }
})();
