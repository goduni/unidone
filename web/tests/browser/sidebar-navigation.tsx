import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";

async function checkPage(title: string) {
  const deadline = performance.now() + 2000;
  let heading = document.querySelector("main h1")?.textContent;
  while (heading !== title) {
    if (performance.now() >= deadline)
      throw new Error(
        `Expected ${title} at ${location.pathname}, found ${heading}`,
      );
    await new Promise((resolve) => setTimeout(resolve, 20));
    heading = document.querySelector("main h1")?.textContent;
  }
  const headers = document.querySelectorAll("header.topbar");
  if (
    headers.length !== 1 ||
    headers[0]?.querySelector(".crumbs strong")?.textContent !== title
  )
    throw new Error(
      title +
        " has headers: " +
        [...headers].map((h) => h.textContent).join(" | "),
    );
}

async function check() {
  history.replaceState(null, "", "/home");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );
  await checkPage("Обзор");
  document.querySelector<HTMLAnchorElement>('aside a[href="/inbox"]')!.click();
  await checkPage("Входящие");
  history.back();
  await checkPage("Обзор");
  return "ok";
}

void check().then(
  (body) => fetch("/result", { method: "POST", body }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
