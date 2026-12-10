import { expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { App } from "../src/app/App";
test("opens the session gate before rendering account data", () => {
  const html = renderToStaticMarkup(<App />);
  expect(html).toContain("Загрузка");
  expect(html).not.toContain("Пространства");
});
