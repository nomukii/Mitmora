// Sends pages asked for over HTTP or at www to the one address of the website. The setting of
// Cloudflare for this would cover c.mitmora.com, too, which has to open over HTTP.
export default {
  fetch(request, env) {
    const url = new URL(request.url);
    if (url.protocol === "https:" && url.hostname === "mitmora.com") return env.ASSETS.fetch(request);
    url.protocol = "https:";
    url.hostname = "mitmora.com";
    return Response.redirect(url.href, 301);
  },
};
