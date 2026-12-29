// Small helpers for building the page.

/** Creates an element; `on…` properties become listeners, the others attributes. */
export function make(tag, properties = {}, ...children) {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(properties)) {
    if (name.startsWith("on")) element.addEventListener(name.slice(2), value);
    else if (value === true) element.setAttribute(name, "");
    else if (value !== undefined && value !== false) element.setAttribute(name, value);
  }
  element.append(...children.flat(Infinity).filter((child) => child !== null && child !== undefined && child !== false));
  return element;
}

export function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `/icons.svg#${name}`);
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  svg.append(use);
  return svg;
}

/** A button with an icon, a label or both. `tip` names one without a label. */
export function button(label, onclick, { symbol, tip, on, kind = "button", disabled, menu } = {}) {
  return make(
    "button",
    {
      type: "button", class: kind, title: tip, "aria-label": label ? undefined : tip, "data-key": label || tip,
      "aria-pressed": on === undefined ? undefined : String(on), "aria-haspopup": menu && "menu", disabled, onclick,
    },
    symbol && icon(symbol),
    label && make("span", {}, label),
  );
}

/** Replaces the children of `container`, keeping its scroll position and the focused control. */
export function fill(container, ...children) {
  const key = container.contains(document.activeElement) && document.activeElement.dataset.key;
  const { scrollTop } = container;
  container.replaceChildren(...children.flat(Infinity).filter(Boolean));
  container.scrollTop = scrollTop;
  if (key) container.querySelector(`[data-key="${CSS.escape(key)}"]`)?.focus({ preventScroll: true });
}

export const toggle = (label, on, onchange) =>
  make("button", { type: "button", class: "switch", role: "switch", "aria-checked": String(on), "aria-label": label, "data-key": label, onclick: () => onchange(!on) });

export const field = (label, value, oninput, more = {}) =>
  make("input", { type: "text", "aria-label": label, "data-key": label, value, spellcheck: "false", autocomplete: "off", autocapitalize: "off", oninput: (event) => oninput(event.target.value), ...more });

export function area(label, value, rows, oninput) {
  const element = make("textarea", { "aria-label": label, rows, spellcheck: "false", autocapitalize: "off", oninput: (event) => oninput(event.target.value) });
  element.value = value;
  return element;
}

/** The part of the page that menus, dialogs and messages appear in. */
let layer;
export const setLayer = (element) => (layer = element);

/** Opens a menu below `anchor` or at a point. Entries are `[label, action, options]`, or null for a line. */
export function openMenu(anchor, entries) {
  const menu = make("div", { class: "menu", role: "menu" });
  const close = () => {
    menu.remove();
    document.removeEventListener("pointerdown", outside, true);
    anchor.focus?.();
  };
  const outside = (event) => menu.contains(event.target) || close();
  for (const entry of entries) {
    if (!entry) {
      menu.append(make("hr"));
      continue;
    }
    const [label, action, { checked, disabled } = {}] = entry;
    menu.append(
      make(
        "button",
        {
          type: "button", role: checked === undefined ? "menuitem" : "menuitemcheckbox", disabled,
          "aria-checked": checked === undefined ? undefined : String(checked), onclick: () => { close(); action(); },
        },
        checked !== undefined && make("i", {}, checked && icon("check")),
        label,
      ),
    );
  }
  menu.addEventListener("keydown", (event) => {
    const items = [...menu.querySelectorAll("button:enabled")];
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step) items.at((items.indexOf(document.activeElement) + step) % items.length).focus();
    else if (event.key === "Escape" || event.key === "Tab") close();
    else return;
    event.preventDefault();
  });
  layer.append(menu);
  const frame = layer.getBoundingClientRect();
  const at = anchor.getBoundingClientRect?.() ?? { left: anchor.x, right: anchor.x, bottom: anchor.y };
  const left = Math.min(at.left - frame.left, frame.width - menu.offsetWidth - 8);
  const top = Math.min(at.bottom - frame.top + 4, frame.height - menu.offsetHeight - 8);
  menu.style.left = `${Math.max(left, 8)}px`;
  menu.style.top = `${Math.max(top, 8)}px`;
  menu.querySelector("button:enabled")?.focus({ preventScroll: true });
  document.addEventListener("pointerdown", outside, true);
}

export function toast(text, problem = false) {
  let stack = layer.querySelector(".toasts");
  if (!stack) layer.append((stack = make("div", { class: "toasts", role: "status" })));
  const message = make("p", { class: problem ? "problem" : undefined }, text);
  stack.append(message);
  setTimeout(() => message.remove(), 4000);
}

/** Shows a dialog within the demo. `build` gets the function that closes it. */
export function openDialog(label, kind, build) {
  const before = document.activeElement;
  const close = () => {
    shade.remove();
    before?.focus?.({ preventScroll: true });
  };
  const box = make("div", { class: `dialog ${kind}`, role: "dialog", "aria-modal": "true", "aria-label": label, tabindex: "-1" });
  const shade = make("div", { class: "shade", onpointerdown: (event) => event.target === shade && close() }, box);
  shade.addEventListener("keydown", (event) => {
    if (event.key === "Escape") return close();
    if (event.key !== "Tab") return;
    const stops = [...box.querySelectorAll("button:enabled, input, select, textarea")];
    const edge = event.shiftKey ? stops[0] : stops.at(-1);
    if (document.activeElement === edge || document.activeElement === box) {
      event.preventDefault();
      (event.shiftKey ? stops.at(-1) : stops[0])?.focus();
    }
  });
  fill(box, build(close));
  layer.append(shade);
  box.focus({ preventScroll: true });
}

export async function copy(text, done) {
  try {
    await navigator.clipboard.writeText(text);
    toast(done);
  } catch (error) {
    toast(String(error), true);
  }
}

export function save(name, content, type = "application/octet-stream") {
  const link = make("a", { href: URL.createObjectURL(new Blob([content], { type })), download: name });
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}
