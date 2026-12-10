import { useState } from "react";
import { list } from "../../shared/decode";
import { ActionForm } from "../../shared/forms";
import { api, write } from "../../shared/http";
import { useTr, type Locale } from "../../shared/i18n";
import {
  LABEL_COLORS,
  projectLabel,
  type LabelColor,
  type ProjectLabel,
} from "../../shared/labels";
import { Picker } from "../../shared/picker";
import { Result, useRead } from "../../shared/read";
import { Button, Dialog, Feedback, Icon, IconButton } from "../../shared/ui";

const LABEL_COLOR_LABELS: Record<LabelColor, Record<Locale, string>> = {
  gray: { ru: "Серый", en: "Gray" },
  blue: { ru: "Синий", en: "Blue" },
  green: { ru: "Зелёный", en: "Green" },
  yellow: { ru: "Жёлтый", en: "Yellow" },
  orange: { ru: "Оранжевый", en: "Orange" },
  red: { ru: "Красный", en: "Red" },
  purple: { ru: "Фиолетовый", en: "Purple" },
  pink: { ru: "Розовый", en: "Pink" },
};

function LabelDialog({
  path,
  editing,
  close,
  reload,
}: {
  path: string;
  editing: ProjectLabel | null;
  close: () => void;
  reload: () => void;
}) {
  const { locale, tr } = useTr();
  const [name, setName] = useState(editing?.name ?? "");
  const [color, setColor] = useState<LabelColor>(editing?.color ?? "blue");
  const trimmed = name.trim();
  const valid = trimmed.length > 0 && [...trimmed].length <= 40;
  return (
    <Dialog
      title={
        editing
          ? tr("Изменить метку", "Edit label")
          : tr("Новая метка", "New label")
      }
      close={close}
    >
      <ActionForm
        label={
          editing
            ? tr("Сохранить", "Save")
            : tr("Создать метку", "Create label")
        }
        canSubmit={valid}
        submit={() =>
          editing
            ? write("/api" + path + "/labels/" + editing.id, "PATCH", {
                name: trimmed,
                color,
              })
            : write("/api" + path + "/labels", "POST", {
                name: trimmed,
                color,
              })
        }
        committed={() => {
          reload();
          close();
        }}
      >
        <label>
          {tr("Название", "Name")}
          <input
            data-initial-focus
            required
            value={name}
            placeholder={tr("Например, баг или срочно", "e.g., bug or urgent")}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <Picker
          label={tr("Цвет", "Color")}
          value={color}
          onChange={(value) => setColor(value as LabelColor)}
          options={LABEL_COLORS.map((item) => ({
            value: item.value,
            label: LABEL_COLOR_LABELS[item.value][locale],
          }))}
        />
        <Button variant="quiet" onClick={close}>
          {tr("Отмена", "Cancel")}
        </Button>
      </ActionForm>
    </Dialog>
  );
}

export function ProjectLabels({
  path,
  writable,
}: {
  path: string;
  writable: boolean;
}) {
  const { tr } = useTr();
  const data = useRead(
    path + "/labels",
    (signal) =>
      api("/api" + path + "/labels", { signal }).then(list(projectLabel)),
    true,
  );
  const [dialog, setDialog] = useState<"create" | ProjectLabel | null>(null);
  return (
    <section>
      <div className="section-title">
        <h2>{tr("Метки", "Labels")}</h2>
        {data.state.status === "ready" && (
          <small>{data.state.value.length}</small>
        )}
        {writable && (
          <IconButton
            icon="plus"
            label={tr("Создать метку", "Create label")}
            aria-haspopup="dialog"
            onClick={() => setDialog("create")}
          />
        )}
      </div>
      {dialog && (
        <LabelDialog
          path={path}
          editing={dialog === "create" ? null : dialog}
          close={() => setDialog(null)}
          reload={data.reload}
        />
      )}
      <Result data={data}>
        {(items) =>
          items.length ? (
            <ul className="project-labels-list">
              {items.map((item) => (
                <li key={item.id} className="project-label-row">
                  <span className="label-chip" data-color={item.color}>
                    {item.name}
                  </span>
                  {writable && (
                    <span className="project-label-actions">
                      <IconButton
                        icon="edit"
                        size={14}
                        label={tr(
                          "Изменить метку {name}",
                          "Edit label {name}",
                          {
                            name: item.name,
                          },
                        )}
                        onClick={() => setDialog(item)}
                      />
                      <ActionForm
                        label={tr("Удалить", "Delete")}
                        variant="danger"
                        submit={() =>
                          write("/api" + path + "/labels/" + item.id, "DELETE")
                        }
                        committed={data.reload}
                      />
                    </span>
                  )}
                </li>
              ))}
            </ul>
          ) : (
            <Feedback kind="empty">
              {tr("Меток пока нет.", "No labels yet.")}
              {writable && (
                <>
                  {" "}
                  <Button variant="quiet" onClick={() => setDialog("create")}>
                    <Icon name="plus" size={13} />
                    {tr("Добавить первую метку", "Add first label")}
                  </Button>
                </>
              )}
            </Feedback>
          )
        }
      </Result>
    </section>
  );
}
