// The line above the look settings when a change did not reach the server, with a second try.

import { t } from "../i18n";
import { useSaveFailure } from "./look";

export function NotSaved({ keys }: { keys: string[] }) {
  const failure = useSaveFailure(keys);
  if (!failure) return null;
  return (
    <p className="bad" role="alert">
      {t("chat.look.notSaved", { error: failure.error })}{" "}
      <button type="button" className="btn sm ghost" onClick={failure.retry}>
        {t("system.retry")}
      </button>
    </p>
  );
}
