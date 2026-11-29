import { useEffect, useRef } from "react";
import Head from "next/head";
import Script from "next/script";
import { alternates, locales } from "../site/locales";
import { localizeHtml } from "../site/localizeHtml";
import { initSymbolWaves } from "./symbol-waves";
import bodyTemplate from "../site/template.html";

export function LandingPage({ locale }) {
  const content = locales[locale] ?? locales.en;
  const assetBase = process.env.NEXT_PUBLIC_BASE_PATH ?? "/monapad";
  const html = localizeHtml(bodyTemplate, content);
  const shell = useRef(null);
  useEffect(() => {
    const cleanups = Array.from(shell.current.querySelectorAll(".symbol-waves"), initSymbolWaves);
    return () => cleanups.forEach(dispose => dispose());
  }, [html]);

  const previewImage = `${alternates.en}media/monapad_product_preview.png`;
  const structuredData = {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    name: "Monapad",
    ...(content.alternateName?.length ? { alternateName: content.alternateName } : {}),
    applicationCategory: "TextEditor",
    operatingSystem: "Windows",
    url: content.canonical,
    description: content.description,
  };

  return (
    <>
      <Head>
        <title>{content.title}</title>
        <meta name="description" content={content.description} />
        {content.keywords?.length && <meta name="keywords" content={content.keywords.join(", ")} />}
        <link rel="canonical" href={content.canonical} />
        {Object.entries(alternates).map(([hrefLang, href]) => (
          <link key={hrefLang} rel="alternate" hrefLang={hrefLang} href={href} />
        ))}
        <meta property="og:type" content="website" />
        <meta property="og:url" content={content.canonical} />
        <meta property="og:title" content={content.shortTitle} />
        <meta property="og:description" content={content.description} />
        <meta property="og:locale" content={content.ogLocale} />
        <meta property="og:image" content={previewImage} />
        <meta property="og:image:secure_url" content={previewImage} />
        <meta property="og:image:type" content="image/png" />
        <meta property="og:image:width" content="1497" />
        <meta property="og:image:height" content="841" />
        <meta property="og:image:alt" content={content.previewAlt} />
        <meta property="og:site_name" content="Monapad" />
        <meta name="twitter:card" content="summary_large_image" />
        <meta name="twitter:title" content={content.shortTitle} />
        <meta name="twitter:description" content={content.description} />
        <meta name="twitter:image" content={previewImage} />
        <meta name="twitter:image:alt" content={content.previewAlt} />
        <link rel="icon" href={`${assetBase}/media/favicon.ico`} />
        <link rel="icon" type="image/png" sizes="48x48" href={`${assetBase}/media/favicon-48.png`} />
        <link rel="icon" type="image/svg+xml" sizes="any" href={`${assetBase}/media/favicon.svg?v=7`} />
        <script type="application/ld+json" dangerouslySetInnerHTML={{ __html: JSON.stringify(structuredData) }} />
      </Head>
      {locale === "en" && (
        <Script id="locale-redirect" strategy="beforeInteractive">
          {`
            try {
              if (!localStorage.getItem("monapad-locale")) {
                var prefersJapanese = navigator.languages
                  ? navigator.languages.some(function (language) { return /^ja\\b/i.test(language); })
                  : /^ja\\b/i.test(navigator.language || "");
                if (prefersJapanese && !/\\/ja\\/?$/.test(location.pathname)) {
                  location.replace("${assetBase}/ja/");
                }
              }
            } catch (_) {}
          `}
        </Script>
      )}
      <div ref={shell} className="site-shell" dangerouslySetInnerHTML={{ __html: html }} />
      <Script async src="https://www.googletagmanager.com/gtag/js?id=G-F2LNNGM5B3" />
      <Script id="gtag" strategy="afterInteractive">
        {`
          window.dataLayer = window.dataLayer || [];
          function gtag(){dataLayer.push(arguments);}
          gtag("js", new Date());
          gtag("config", "G-F2LNNGM5B3");
        `}
      </Script>
      <Script src={`${assetBase}/scripts/site.js`} strategy="afterInteractive" />
      <Script type="module" src={`${assetBase}/scripts/hero-mockup.js`} strategy="afterInteractive" />
      <Script type="module" src={`${assetBase}/scripts/feature-editors.js`} strategy="afterInteractive" />
    </>
  );
}
