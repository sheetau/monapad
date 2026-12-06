import editorWindow from "./editor-window.html";

function headerBlurRadius(position) {
  return 10 * (1 - position) ** 2;
}

// Interpolate neighboring Gaussian kernels on one backdrop sample. The RGB weights
// sum to one at every height, so the output has no transparent gaps or strip edges.
function createHeaderBlur() {
  const intervals = 12;
  const step = 100 / intervals;
  const ramp = '<svg xmlns="http://www.w3.org/2000/svg" width="1" height="128"><linearGradient id="g" x2="0" y2="1"><stop stop-color="black"/><stop offset=".5" stop-color="white"/><stop offset="1" stop-color="black"/></linearGradient><rect width="1" height="128" fill="url(#g)"/></svg>';
  const weightImage = `data:image/svg+xml,${encodeURIComponent(ramp)}`;
  const passes = [];
  for (let i = 0; i <= intervals; i++) {
    const radius = headerBlurRadius(i / intervals);
    const top = (i - 1) * step;
    const band = `x="0" width="100%" y="${top}%" height="${2 * step}%"`;
    passes.push(`
      <feImage ${band} preserveAspectRatio="none" href="${weightImage}" result="weight"/>
      <feGaussianBlur in="SourceGraphic" stdDeviation="${radius}" edgeMode="duplicate" ${band} result="blurred"/>
      <feComposite in="blurred" in2="weight" operator="arithmetic" k1="1" result="weighted${i}"/>`);
    if (i > 0) {
      const previous = i === 1 ? "weighted0" : `sum${i - 1}`;
      passes.push(`<feComposite in="${previous}" in2="weighted${i}" operator="arithmetic" k2="1" k3="1" result="sum${i}"/>`);
    }
  }
  return `<svg width="0" height="0" aria-hidden="true"><defs>
    <filter id="header-blur" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB">
      ${passes.join("")}
    </filter></defs></svg>`;
}
const headerBlur = createHeaderBlur();

// On iOS each layer samples the page directly. Paint the weakest first, then
// fade each stronger sample into its neighbor using the same radius curve.
const nativeBlurLayers = [0.75, 0.5, 0.25, 0].map(position => {
  const radius = headerBlurRadius(position);
  return `<span style="--blur-radius:${radius}px;--fade-start:${position * 100}%;--fade-end:${(position + 0.25) * 100}%"></span>`;
}).join("");

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function replaceText(value, search, replacement) {
  const pattern = escapeRegExp(search).replace(/\s+/g, "\\s+");
  return value.replace(new RegExp(pattern, "g"), replacement);
}

function createLanguageSwitcher(locale, assetBase) {
  const label = locale.code === "ja" ? "言語" : "Language";
  const currentLabel = locale.code === "ja" ? "日本語" : "English";
  const options = [["en", "English", `${assetBase}/`], ["ja", "日本語", `${assetBase}/ja/`]];
  const links = options.map(([code, name, href]) =>
    `<a class="language-switcher-option" href="${href}" hreflang="${code}" lang="${code}"${locale.code === code ? ' aria-current="page"' : ""}>
       <span>${name}</span><span class="language-switcher-check" aria-hidden="true">✓</span>
     </a>`
  ).join("");

  return `<details class="language-switcher" data-language-switcher>
            <summary class="language-switcher-button" aria-label="${label} (${currentLabel})">
              <span>${currentLabel}</span>
              <svg viewBox="0 0 8 13" fill="none" aria-hidden="true">
                <path d="M1 12L7 6.5L1 1" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            </summary>
            <nav class="language-switcher-menu" aria-label="${label}">${links}</nav>
          </details>`;
}

export function localizeHtml(template, locale) {
  const assetBase = process.env.NEXT_PUBLIC_BASE_PATH ?? "/monapad";
  let html = template
    .replace("{{headerBlur}}", headerBlur)
    .replace("{{nativeBlurLayers}}", nativeBlurLayers)
    .replaceAll('src="media/', `src="${assetBase}/media/`)
    .replaceAll('href="media/', `href="${assetBase}/media/`);

  const replacements = [...locale.replacements].sort(([a], [b]) => b.length - a.length);

  for (const [source, translation] of replacements) {
    html = replaceText(html, source, translation);
  }

  const themes = ["Ash", "Dark", "Onyx", "Ayu", "Ink"];
  html = html.replace("{{themeButtons}}", themes.map((name, index) =>
    `<button type="button" class="theme-button" data-theme="${name.toLowerCase()}" aria-current="${index === 0}"><span class="theme-swatch" aria-hidden="true"></span>${name}</button>`
  ).join(""));
  function windowMarkup(mount, tabTitle, position) {
    return editorWindow.replace("{{mount}}", mount)
      .replace("{{tabTitle}}", tabTitle)
      .replace("{{position}}", position);
  }
  html = html.replace("{{heroWindow}}", windowMarkup("data-editor-code", "# Studio Journal", "2:17"))
    .replace("{{themeWindow}}", windowMarkup("data-theme-editor", "# Evening Notes", "1:16"));

  return html.replace(
    /(\s*)<\/div>(\s*)<\/div>(\s*)<\/footer>\s*$/,
    `$1${createLanguageSwitcher(locale, assetBase)}$1</div>$2</div>$3</footer>`,
  );
}
