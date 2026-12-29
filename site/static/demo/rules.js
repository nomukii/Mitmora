// The dialog with the rules, and the preview of a single one.
import { t, say } from "./text.js";
import { make, button, field, fill, openDialog, toast } from "./dom.js";
import { parseFilter } from "./filter.js";
import { applyField } from "./proxy.js";
import { compare } from "./formats.js";

export const newRule = (more = {}) => ({
  title: t("groups-default-rule"), enabled: true, kind: "field", filter: "~all", side: "request", field: "header", name: "", value: "", effect: "delay", amount: 500, ...more,
});

export function openRules(app, chosen) {
  const draft = app.rules.map((rule) => ({ ...rule, original: rule }));
  let current = draft.find((rule) => rule.original === chosen) ?? draft[0];

  openDialog(t("groups-title"), "wide", (close) => {
    const list = make("div", { class: "rule-list" });
    const form = make("div", { class: "rule-form" });

    const draw = () => {
      fill(
        list,
        make("p", {}, `${t("groups-default")} (${draft.length})`),
        draft.map((rule) =>
          make(
            "div",
            {},
            make("input", { type: "checkbox", checked: rule.enabled, "aria-label": `${t("rule-enabled")}: ${rule.title}`, onchange: (event) => (rule.enabled = event.target.checked) }),
            button(rule.title, () => { current = rule; draw(); }, { kind: "part-button", on: rule === current }),
          ),
        ),
      );
      fill(form, current ? edit(current) : make("p", { class: "note" }, t("groups-empty")));
    };

    const label = (text, control) => make("label", {}, text, control);
    const choice = (rule, name, values) =>
      make("div", { class: "part" }, values.map(([value, text]) => button(text, () => { rule[name] = value; draw(); }, { kind: "part-button", on: rule[name] === value })));

    const edit = (rule) => {
      const json = rule.field === "json";
      const units = { delay: "ms", timeout: "ms", cut: "B" };
      return [
        make(
          "div",
          { class: "part" },
          make("b", {}, t("groups-rule-name")),
          button(t("detail-delete"), () => { draft.splice(draft.indexOf(rule), 1); [current] = draft; draw(); }),
        ),
        field(t("groups-rule-name"), rule.title, (text) => (rule.title = text)),
        make(
          "select",
          { "aria-label": say("规则类型", "Kind of rule"), "data-key": "kind", onchange: (event) => { rule.kind = event.target.value; draw(); } },
          [["field", t("opt-field-title")], ["network", t("opt-network-title")]].map(([value, text]) => make("option", { value, selected: rule.kind === value }, text)),
        ),
        label(t("groups-filter"), field(t("groups-filter"), rule.filter, (text) => (rule.filter = text), { placeholder: "~u /api/ & ~m GET" })),
        rule.kind === "network"
          ? [
              choice(rule, "effect", [["delay", t("groups-delay")], ["timeout", t("groups-timeout")], ["cut", t("groups-cut")]]),
              make("div", { class: "line" }, make("input", { type: "number", min: "0", max: "20000", value: rule.amount, "aria-label": t("groups-delay"), oninput: (event) => (rule.amount = Math.min(Number(event.target.value) || 0, 20000)) }), units[rule.effect]),
              rule.effect === "cut" && make("p", { class: "note" }, t("groups-cut-hint")),
              rule.effect === "timeout" && make("p", { class: "note" }, t("groups-timeout-hint")),
            ]
          : [
              make("div", { class: "line" }, choice(rule, "side", [["request", t("rule-request")], ["response", t("rule-response")]]), choice(rule, "field", [["header", t("groups-header")], ["json", "JSON"]])),
              label(t(json ? "groups-pointer" : "groups-name"), field(t("groups-name"), rule.name, (text) => (rule.name = text), { placeholder: json ? "/items/0/status" : "X-Debug" })),
              label(t(json ? "groups-json-value" : "groups-value"), field(t("groups-value"), rule.value, (text) => (rule.value = text), { placeholder: json ? '"ready"' : "{{method}} {{path}}" })),
              preview(rule),
            ],
      ];
    };

    const preview = (rule) => {
      const result = make("div", { class: "changes" });
      const run = () => {
        const sample = app.selected ?? app.flows[0];
        const say_ = (text) => result.replaceChildren(make("p", { class: "note" }, text));
        if (!sample?.[rule.side]) return say_(t("groups-no-stage"));
        try {
          if (!parseFilter(rule.filter || "~all")(sample)) return say_(t("rule-filter-mismatch"));
        } catch (error) {
          return say_(error.message);
        }
        const changed = { ...sample, request: structuredClone(sample.request), response: structuredClone(sample.response) };
        const outcome = applyField(rule, sample, changed[rule.side]);
        if (outcome !== "applied") return say_(t(outcome === "unchanged" ? "rule-unchanged" : "rule-invalid-value"));
        result.replaceChildren(
          ...compare(sample, changed).parts.flatMap(([title, lines]) => (lines.length ? [make("h5", {}, title), ...lines.map((line) => make("code", { class: line[0] === "-" ? "gone" : line[0] === "+" ? "new" : "" }, line))] : [])),
        );
      };
      const sample = app.selected ?? app.flows[0];
      return make("div", { class: "preview" }, button(t("groups-preview"), run, { disabled: !sample }), sample && make("small", {}, ` #${sample.index} ${sample.method} ${sample.host}${sample.path}`), result);
    };

    const apply = () => {
      try {
        draft.forEach((rule) => parseFilter(rule.filter || "~all"));
      } catch (error) {
        toast(error.message, true);
        return;
      }
      app.setRules(draft.map(({ original, ...rule }) => (original ? Object.assign(original, rule) : rule)));
      close();
    };
    draw();
    return [
      make("div", { class: "part title" }, make("h3", {}, t("groups-title")), button(t("groups-add-rule"), () => { draft.push((current = newRule())); draw(); })),
      make("div", { class: "rule-editor" }, list, form),
      make("div", { class: "part end" }, button(t("plugin-cancel"), close), button(t("settings-apply"), apply, { kind: "button primary" })),
    ];
  });
}
