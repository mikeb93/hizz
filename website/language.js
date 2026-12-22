// The start page is German. Visitors whose browser prefers another language get the English page.
{
  // The app links to #download in its own language, and links on this website are a choice, too.
  const chosen = location.hash || document.referrer.startsWith(`${location.origin}/`);
  // Search engines should find both pages.
  const isCrawler = /bot|crawl|spider/i.test(navigator.userAgent);
  if (!chosen && !isCrawler && !/^de\b/i.test(navigator.language)) location.replace('en.html');
}
