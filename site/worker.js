// Sends pages asked for over HTTP or at www to the one address of the website, and keeps the
// downloads of the home pages at the latest release. The setting of Cloudflare for the former
// would cover c.mitmora.com, too, which has to open over HTTP.
const LATEST = "https://github.com/nomukii/Mitmora/releases/latest";
const MINUTE = 60_000;

let version = "";
let checkAfter = 0;

/** The version `LATEST` redirects to; the last known one, or none, while GitHub does not answer. */
async function latestVersion() {
  if (Date.now() < checkAfter) return version;
  checkAfter = Date.now() + MINUTE;
  try {
    const answer = await fetch(LATEST, { redirect: "manual", signal: AbortSignal.timeout(2000) });
    const found = /\/tag\/v(\d+\.\d+\.\d+)$/.exec(answer.headers.get("location") ?? "")?.[1];
    if (found) {
      version = found;
      checkAfter = Date.now() + 10 * MINUTE;
    }
  } catch {
    // The page shows the release it was built with.
  }
  return version;
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.protocol !== "https:" || url.hostname !== "mitmora.com") {
      url.protocol = "https:";
      url.hostname = "mitmora.com";
      return Response.redirect(url.href, 301);
    }
    if (url.pathname !== "/" && url.pathname !== "/en/") return env.ASSETS.fetch(request);

    // The tag of the file does not tell whether the version within the page has changed.
    const headers = new Headers(request.headers);
    headers.delete("if-none-match");
    const [page, latest] = await Promise.all([env.ASSETS.fetch(new Request(request, { headers })), latestVersion()]);
    const html = await page.text();
    const built = /\/releases\/download\/v([\d.]+)\//.exec(html)?.[1];
    const response = new Response(latest && built ? html.replaceAll(built, latest) : html, page);
    response.headers.delete("etag");
    return response;
  },
};
