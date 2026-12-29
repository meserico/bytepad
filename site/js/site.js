const word = document.getElementById("word");
const carets = document.querySelectorAll(".demo b");
function type() {
  for (const caret of carets) caret.textContent = word.value;
}
word.addEventListener("input", type);
type();

const themes = document.getElementById("themes");
const image = themes.querySelector("figure img");
function applyTheme(input) {
  const colors = input.parentElement.style;
  for (const property of colors) themes.style.setProperty(property, colors.getPropertyValue(property));
  const base = input.dataset.image;
  image.srcset = `${base}-1200.webp 1200w, ${base}-2400.webp 2400w`;
  image.src = `${base}-1200.webp`;
}
themes.addEventListener("change", (event) => applyTheme(event.target));
const chosen = themes.querySelector("input:checked");
if (!chosen.defaultChecked) applyTheme(chosen);

const search = document.getElementById("search");
const none = document.querySelector(".none");
const syntaxes = document.querySelectorAll(".syntaxes .names li");
search.addEventListener("input", () => {
  const text = search.value.trim().toLowerCase();
  let found = 0;
  for (const item of syntaxes) {
    const match = item.textContent.toLowerCase().includes(text);
    item.classList.toggle("off", !match);
    item.classList.toggle("on", match && text !== "");
    found += match;
  }
  none.textContent = found ? "" : none.dataset.none;
});

const langs = document.querySelector(".langs");
document.addEventListener("click", (event) => {
  if (!langs.contains(event.target)) langs.open = false;
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") langs.open = false;
});
