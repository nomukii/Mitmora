// The download button of the home pages leads to the file for the visitor's system.
const system = /Windows/.test(navigator.userAgent) ? "windows" : /Macintosh/.test(navigator.userAgent) && !navigator.maxTouchPoints ? "mac" : "";
const file = document.querySelector(`[data-system="${system}"]`);
if (file) {
  const button = document.querySelector(".button");
  button.href = file.href;
  button.textContent = file.dataset.label;
}

// Marks the section being read in the table of contents, and folds it on narrow screens.
const contents = document.querySelector(".contents");
if (contents) {
  const narrow = matchMedia("(max-width: 52rem)");
  const fold = () => (contents.open = !narrow.matches);
  narrow.addEventListener("change", fold);
  fold();

  const links = [...contents.querySelectorAll("a")];
  const headings = links.map((link) => document.getElementById(decodeURIComponent(link.hash.slice(1))));
  let current;
  const mark = () => {
    let index = headings.findLastIndex((heading) => heading.getBoundingClientRect().top < 120);
    if (innerHeight + scrollY >= document.documentElement.scrollHeight - 2) index = links.length - 1;
    if (links[index] === current) return;
    current?.removeAttribute("aria-current");
    current = links[index];
    current?.setAttribute("aria-current", "true");
    if (!narrow.matches) current?.scrollIntoView({ block: "nearest" });
  };
  addEventListener("scroll", mark, { passive: true });
  mark();
}
