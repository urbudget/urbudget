// The way from the app to the website's getting-started guide: a quiet link on the welcome screen
// and the foot of the Learn page. Opened in the browser as the privacy policy is.
import { cloud } from "./cloud";
import { errorText } from "./format";
import { useToast } from "./ui";
import { t } from "./i18n";

/** The guide's page on urbudget.app. */
export const GUIDE_PATH = "/getting-started/";

export function useOpenGuide() {
  const toast = useToast();
  return () => void cloud.open(GUIDE_PATH).catch((e) => toast({ message: errorText(e), tone: "error" }));
}

export function HowThisWorksLink() {
  const open = useOpenGuide();
  return (
    <button type="button" className="link-button" onClick={open}>
      {t("How this works")}
    </button>
  );
}
