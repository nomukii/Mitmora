// The words of the app come from its own language files, see `demo_data` in xtask/src/site.rs.
export const chinese = document.documentElement.lang.startsWith("zh");
export const data = await (await fetch(`/demo/data.${chinese ? "zh" : "en"}.json`)).json();

/** A message of the app with its variables filled in. The key must be a literal. */
export const t = (key, values = {}) => data.strings[key].replace(/\{ \$(\w+) \}/g, (_, name) => values[name]);

/** Words that only the demo needs. */
export const say = (zh, en) => (chinese ? zh : en);
