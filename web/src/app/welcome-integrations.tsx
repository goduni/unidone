import { useState } from "react";
import { ActionForm } from "../shared/forms";
import { api } from "../shared/http";
import { useTr } from "../shared/i18n";
import { Icon } from "../shared/ui";

export function RestGuide() {
  const { tr } = useTr();
  const [response, show] = useState<string | null>(null);
  return (
    <section
      className="guide-console"
      aria-label={tr("Пример запроса REST API", "REST API request example")}
    >
      <header>
        <Icon name="code" />
        <h2>{tr("Консоль запроса", "Request console")}</h2>
      </header>
      <div className="guide-console-body">
        <div className="guide-method">
          <b>GET</b>
          <code>/api/spaces</code>
        </div>
        <ActionForm
          label={
            response === null
              ? tr("Выполнить запрос", "Run request")
              : tr("Повторить запрос", "Run again")
          }
          submit={async () => {
            show(null);
            return JSON.stringify(await api("/api/spaces"), null, 2);
          }}
          done={show}
        />
      </div>
      <footer>
        <small>{tr("Ответ сервера", "Server response")}</small>
        <output aria-live="polite">
          {response === null
            ? tr(
                "Здесь появится список ваших пространств.",
                "Your list of spaces will appear here.",
              )
            : tr("Получен ответ.", "Response received.")}
        </output>
        {response !== null && (
          <textarea
            aria-label={tr("Ответ в формате JSON", "JSON response")}
            readOnly
            spellCheck={false}
            rows={Math.min(12, response.split("\n").length)}
            value={response}
          />
        )}
      </footer>
    </section>
  );
}
