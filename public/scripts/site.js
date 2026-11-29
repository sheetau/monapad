// download buttons
      const downloadButtons = document.querySelectorAll(".app-download");
      function trackClickEvent() {
        if (typeof gtag === "function") {
          gtag("event", "download_click", {
            event_category: "Download",
            event_label: "Windows Setup",
          });
        }
      }
      async function handleWindowsDownload(event) {
        event.preventDefault();
        trackClickEvent();

        try {
          const response = await fetch("https://api.github.com/repos/sheetau/monapad/releases/latest");
          const data = await response.json();
          const asset = data.assets.find((item) => item.name.match(/^Monapad-Setup-.*\.exe$/));

          if (asset) {
            setTimeout(() => {
              window.location.href = asset.browser_download_url;
            }, 200);
          } else {
            alert("Windows installer not found.");
          }
        } catch (error) {
          console.error("Download error:", error);
          alert("Failed to fetch the latest release information.");
        }
      }
      downloadButtons.forEach((button) => {
        button.addEventListener("click", handleWindowsDownload);
      });

      // shortcuts
      const commandSearchInput = document.getElementById("commandSearchInput");
      const commandSearchResults = document.getElementById("commandSearchResults");
      const japanese = document.documentElement.lang === "ja";
      const shortcutCommands = [
        ["Split right", "右に分割", "Ctrl + \\"],
        ["Split Up", "上に分割", "Ctrl + K, Ctrl + \\"],
        ["Split Left", "左に分割", ""],
        ["Split Down", "下に分割", ""],
        ["New Window", "新規ウィンドウ", "Ctrl + N"],
        ["Open in New Window", "新規ウィンドウで開く", "Ctrl + Alt + N"],
        ["Reopen Closed Tab", "閉じたタブを開く", "Ctrl + Shift + T"],
        ["Move Line Up", "行を上へ移動", "Alt + ↑"],
        ["Move Line Down", "行を下へ移動", "Alt + ↓"],
        ["Copy Line Up", "行を上へコピー", "Shift + Alt + ↑"],
        ["Copy Line Down", "行を下へコピー", "Shift + Alt + ↓"],
        ["Add Cursor Above", "上にカーソルを追加", "Ctrl + Alt + ↑"],
        ["Add Cursor Below", "下にカーソルを追加", "Ctrl + Alt + ↓"],
        ["Go to heading", "見出しへ移動", "Ctrl + Shift + O"],
        ["Toggle Heading 1", "見出し 1 の切り替え", "Ctrl + Shift + 1"],
        ["Toggle Heading 2", "見出し 2 の切り替え", "Ctrl + Shift + 2"],
        ["Toggle Heading 3", "見出し 3 の切り替え", "Ctrl + Shift + 3"],
        ["Fold headings", "見出しを折りたたむ", "Ctrl + K, Ctrl + 0"],
        ["Find", "検索", "Ctrl + F"],
        ["Replace", "置換", "Ctrl + H"],
        ["Search tabs and Notes", "タブとNotesを検索", "Ctrl + Shift + F"],
        ["Quick open", "ファイルをすばやく開く", "Ctrl + P"],
        ["Save", "保存", "Ctrl + S"],
        ["Save As", "名前を付けて保存", "Ctrl + Shift + S"],
        ["Save As Note", "ノートとして保存", "Ctrl + Alt + S"],
      ].map(([en, ja, key]) => ({ name: japanese ? ja : en, key }));
      function cycleCommandSearch(commands) {
        if (!commandSearchInput || !commandSearchResults) return;

        const queries = japanese
          ? ["分割", "行", "見出し", "カーソル", "保存"]
          : ["split", "line", "heading", "cursor", "save"];
        const typeDelay = 70;
        const deleteDelay = 45;
        const holdDelay = 1400;
        let queryIndex = 0;
        let isCommandListVisible = false;
        let isDocumentVisible = !document.hidden;
        let lastRenderedQuery = null;
        const activeResolvers = new Set();

        const isActive = () => isCommandListVisible && isDocumentVisible;
        const notifyActivityChange = () => {
          activeResolvers.forEach((resolve) => resolve());
          activeResolvers.clear();
        };
        const waitForActivityChange = () => new Promise((resolve) => activeResolvers.add(resolve));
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

            if (timedOut) {
              remaining = 0;
            } else {
              remaining -= performance.now() - startedAt;
            }
          }
        };
        const normalize = (value) => value.toLowerCase();
        const sortedCommands = [...commands]
          .map((command) => ({ ...command, normalizedName: normalize(command.name) }))
          .sort((a, b) => a.name.localeCompare(b.name));
        const matchCache = new Map();
        const resultCache = new Map();
        const getMatches = (query) => {
          const normalizedQuery = normalize(query);
          if (!matchCache.has(normalizedQuery)) {
            matchCache.set(
              normalizedQuery,
              sortedCommands.filter((command) => !normalizedQuery || command.normalizedName.includes(normalizedQuery)),
            );
          }

          return matchCache.get(normalizedQuery);
        };

        const appendHighlightedText = (parent, text, query) => {
          const normalizedText = normalize(text);
          const normalizedQuery = normalize(query);
          const matchIndex = normalizedText.indexOf(normalizedQuery);

          if (!query || matchIndex === -1) {
            parent.append(text);
            return;
          }

          parent.append(text.slice(0, matchIndex));
          const mark = document.createElement("mark");
          mark.textContent = text.slice(matchIndex, matchIndex + query.length);
          parent.append(mark, text.slice(matchIndex + query.length));
        };

        const renderResults = (query) => {
          if (!resultCache.has(query)) {
            const fragment = document.createDocumentFragment();
            const matches = getMatches(query);

            matches.forEach((match, index) => {
              const row = document.createElement("div");
              row.className = `command-label${index === 0 ? " active" : ""}`;

              const name = document.createElement("span");
              name.className = "command-name";
              const key = document.createElement("span");
              key.className = "command-key";

              appendHighlightedText(name, match.name, query);
              key.textContent = match.key;
              row.append(name, key);
              fragment.append(row);
            });

            resultCache.set(query, fragment);
          }

          commandSearchResults.replaceChildren(resultCache.get(query).cloneNode(true));
        };

        const queryText = document.createElement("span");
        const caret = document.createElement("span");
        queryText.className = "command-query";
        caret.className = "command-input-mark";
        commandSearchInput.replaceChildren(queryText, caret);

        const renderInput = (query) => {
          if (query === lastRenderedQuery) return;
          lastRenderedQuery = query;
          queryText.textContent = query;
          commandSearchInput.classList.toggle("is-empty", !query);
          renderResults(query);
        };

        async function typeQuery(query) {
          for (let length = 1; length <= query.length; length += 1) {
            await waitForActive();
            renderInput(query.slice(0, length));
            await wait(typeDelay);
          }
        }

        async function deleteQuery(query) {
          for (let length = query.length - 1; length >= 0; length -= 1) {
            await waitForActive();
            renderInput(query.slice(0, length));
            await wait(deleteDelay);
          }
        }

        async function run() {
          while (true) {
            const query = queries[queryIndex];
            queryIndex = (queryIndex + 1) % queries.length;
            await typeQuery(query);
            await wait(holdDelay);
            await deleteQuery(query);
            await wait(260);
          }
        }

        const commandList = commandSearchInput.closest(".command-list");
        const commandListObserver = new IntersectionObserver(
          ([entry]) => {
            isCommandListVisible = entry.isIntersecting;
            notifyActivityChange();
          },
          { threshold: 0 },
        );
        if (commandList) commandListObserver.observe(commandList);
        document.addEventListener("visibilitychange", () => {
          isDocumentVisible = !document.hidden;
          notifyActivityChange();
        });

        renderInput("");
        run();
      }
      cycleCommandSearch(shortcutCommands);
      const languageSwitcher = document.querySelector("[data-language-switcher]");
      const languageSwitcherButton = languageSwitcher?.querySelector("[data-language-switcher-button]");
      const languageOptions = languageSwitcher ? [...languageSwitcher.querySelectorAll("[data-language-value]")] : [];
      const setLanguageMenuOpen = (isOpen) => {
        languageSwitcher?.classList.toggle("is-open", isOpen);
        languageSwitcherButton?.setAttribute("aria-expanded", String(isOpen));
      };
      languageSwitcherButton?.addEventListener("click", () => {
        setLanguageMenuOpen(!languageSwitcher.classList.contains("is-open"));
      });
      languageOptions.forEach((option) => {
        option.addEventListener("click", () => {
          const value = option.dataset.languageValue;
          if (!value) return;
          localStorage.setItem("monapad-locale", option.dataset.languageCode ?? (value.includes("/ja/") ? "ja" : "en"));
          window.location.href = value;
        });
      });
      document.addEventListener("click", (event) => {
        if (!languageSwitcher?.contains(event.target)) setLanguageMenuOpen(false);
      });
      document.addEventListener("keydown", (event) => {
        if (event.key === "Escape") setLanguageMenuOpen(false);
      });
