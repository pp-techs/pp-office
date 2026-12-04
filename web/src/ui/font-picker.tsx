// The font menu of both editors, as in Google Docs: every family, recent ones
// first, each name in its own face, and weights beside the families that have
// several.

import { ChevronDown } from "lucide-react";
import { ALL_FONTS, recentFonts, rememberFont, stack, WEIGHT_NAMES, weightsOf } from "../fonts";
import { t } from "../i18n";
import { Drop, type MenuItem } from "./kit";

interface Props {
  current: string;
  disabled?: boolean;
  /** `weight` is null for the family's normal one. */
  onPick: (font: string, weight: number | null) => void;
  /** Given where the document can keep a weight: the one at the caret. */
  weight?: number | null;
}

export function FontPicker({ current, disabled, onPick, weight }: Props) {
  const weighted = weight !== undefined;

  const pick = (font: string, w: number | null) => {
    rememberFont(font);
    onPick(font, w);
  };

  const item = (name: string): MenuItem => {
    const weights = weighted ? weightsOf(name) : [];
    const checked = name === current;
    if (!weights.length) return { label: name, font: stack(name), checked, onClick: () => pick(name, null) };
    return {
      label: name,
      font: stack(name),
      checked,
      // A click on the name takes the normal weight, as in Google Docs.
      onClick: () => pick(name, null),
      children: weights.map((w) => ({ label: WEIGHT_NAMES[w]!, font: stack(name), weight: w, checked: checked && (weight ?? 400) === w, onClick: () => pick(name, w === 400 ? null : w) })),
    };
  };

  const items = (): MenuItem[] => {
    const list = ALL_FONTS.map((f) => f.name);
    // A name from a file that we do not know is still listed.
    if (!list.includes(current)) list.unshift(current);
    const recent = recentFonts().slice(0, 3);
    return [...(recent.length ? [...recent.map(item), "sep" as const] : []), ...list.map(item)];
  };

  return <Drop label={<><span className="doc-font-name">{current}</span><ChevronDown size={14} /></>} title={t("Phông chữ")} className="wide doc-font" disabled={disabled} items={items} />;
}
