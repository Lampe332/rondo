// Why the model did not write, with the way out next to it when there is one: loading the model.

import { useState } from "react";
import { setModelLoaded } from "../app/engineLoad";
import { t } from "../i18n";
import type { Fault } from "./store";

export function Refusal({ fault }: { fault: Fault }) {
  const [load, setLoad] = useState<"" | "busy" | "asked" | { failed: string }>("");
  const start = async () => {
    setLoad("busy");
    const failed = await setModelLoaded(true);
    setLoad(failed === null ? "asked" : { failed });
  };
  if (load === "asked")
    return (
      <p className="mm-refusal" role="status">
        {t("memory.load.asked")}
      </p>
    );
  return (
    <div className="mm-refusal">
      <p className="bad" role="alert">
        {typeof load === "object" ? load.failed : fault.text}
      </p>
      {fault.code === "no_model" && (
        <button type="button" className="btn sm solid" disabled={load === "busy"} onClick={() => void start()}>
          {t("memory.load")}
        </button>
      )}
    </div>
  );
}
