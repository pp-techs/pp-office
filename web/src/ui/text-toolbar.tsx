import { t } from "../i18n";
import { useEditorState, type Editor } from "@tiptap/react";
import {
  AlignCenter,
  AlignJustify,
  AlignLeft,
  AlignRight,
  Baseline,
  Bold,
  ChevronDown,
  Highlighter,
  ImageIcon,
  IndentDecrease,
  IndentIncrease,
  Italic,
  Link,
  List,
  ListChecks,
  ListOrdered,
  MessageSquarePlus,
  Minus,
  PaintRoller,
  Plus,
  Printer,
  Redo2,
  RemoveFormatting,
  Table,
  TableProperties,
  Underline,
  Undo2,
  UnfoldVertical,
} from "lucide-react";
import { useEffect, useState } from "react";
import { COMMANDS, tooltip, type CommandId } from "../text/commands";
import { currentSize, DEFAULT_FONT, FONTS, setSize } from "../text/format";
import { copyFormat, pasteFormat, type CopiedFormat } from "../text/paint";
import { Btn, ColorGrid, Drop, Toolbar, ToolGroup } from "./kit";
import { headingLevel, spacingItems, STYLES, styleItems, tableItems, ZOOMS } from "./text-menus";

export function TextToolbar({
  editor,
  onLink,
  onImage,
  onComment,
  onSpacing,
  onTableProps,
  zoom,
  setZoom,
}: {
  editor: Editor;
  onLink: () => void;
  onImage: () => void;
  onComment: () => void;
  onSpacing: () => void;
  onTableProps: () => void;
  zoom: number;
  setZoom: (z: number) => void;
}) {
  const s = useEditorState({
    editor,
    selector: ({ editor: e }) => ({
      bold: e.isActive("bold"),
      italic: e.isActive("italic"),
      underline: e.isActive("underline"),
      link: e.isActive("link"),
      level: headingLevel(e),
      align: (["center", "right", "justify"].find((a) => e.isActive({ textAlign: a })) ?? "left") as string,
      bullet: e.isActive("bulletList"),
      ordered: e.isActive("orderedList"),
      task: e.isActive("taskList"),
      table: e.isActive("table"),
      font: (e.getAttributes("textStyle").fontFamily as string | undefined) ?? (e.isActive("code") || e.isActive("codeBlock") ? "Courier New" : DEFAULT_FONT),
      size: currentSize(e),
      color: (e.getAttributes("textStyle").color as string | undefined) ?? null,
      highlight: (e.getAttributes("highlight").color as string | undefined) ?? null,
      canUndo: e.can().undo(),
      canRedo: e.can().redo(),
    }),
  });
  const c = () => editor.chain().focus();
  /** A command's button props; none of these needs the page around the editor. */
  const cmd = (id: CommandId) => ({ title: tooltip(id), onClick: () => COMMANDS[id].run(editor, undefined as never) });
  const styleLabel = STYLES.find((x) => x.level === s.level)?.label ?? "";

  // Paint format: the next selection takes the look of the text it was picked from.
  const [paint, setPaint] = useState<CopiedFormat | null>(null);
  useEffect(() => {
    if (!paint) return;
    const dom = editor.view.dom;
    const up = () =>
      setTimeout(() => {
        if (editor.state.selection.empty) return;
        pasteFormat(editor, paint);
        setPaint(null);
      });
    const key = (e: KeyboardEvent) => e.key === "Escape" && setPaint(null);
    dom.addEventListener("mouseup", up);
    document.addEventListener("keydown", key);
    dom.classList.add("painting");
    return () => {
      dom.removeEventListener("mouseup", up);
      document.removeEventListener("keydown", key);
      dom.classList.remove("painting");
    };
  }, [paint, editor]);

  return (
    <Toolbar label={t("Định dạng")}>
      <ToolGroup rank={0}>
        <Btn icon={<Undo2 size={17} />} {...cmd("undo")} disabled={!s.canUndo} />
        <Btn icon={<Redo2 size={17} />} {...cmd("redo")} disabled={!s.canRedo} />
        <Btn icon={<Printer size={17} />} {...cmd("print")} />
        <Btn icon={<PaintRoller size={17} />} title={t("Sao chép định dạng")} active={!!paint} onClick={() => setPaint(paint ? null : copyFormat(editor))} />
        <Drop label={<>{zoom}%<ChevronDown size={14} /></>} title={t("Thu phóng")} className="wide" items={() => ZOOMS.map((z) => ({ label: `${z}%`, checked: z === zoom, onClick: () => setZoom(z) }))} />
      </ToolGroup>
      <ToolGroup rank={2}>
        <Drop label={<>{styleLabel}<ChevronDown size={14} /></>} title={t("Kiểu đoạn")} className="wide doc-style" items={() => styleItems(editor)} />
      </ToolGroup>
      <ToolGroup rank={3}>
        <Drop
          label={<><span className="doc-font-name">{s.font}</span><ChevronDown size={14} /></>}
          title={t("Phông chữ")}
          className="wide doc-font"
          items={() => [
            ...(FONTS.includes(s.font) ? [] : [{ label: s.font, checked: true, onClick: () => {} }, "sep" as const]),
            ...FONTS.map((f) => ({
              label: f,
              checked: f === s.font,
              onClick: () => (f === DEFAULT_FONT ? c().unsetFontFamily() : c().setFontFamily(f)).run(),
            })),
          ]}
        />
      </ToolGroup>
      <ToolGroup rank={3}>
        <Btn icon={<Minus size={15} />} {...cmd("sizeDown")} />
        <SizeInput size={s.size} onSet={(pt) => setSize(editor, pt)} />
        <Btn icon={<Plus size={15} />} {...cmd("sizeUp")} />
      </ToolGroup>
      <ToolGroup rank={1}>
        <Btn icon={<Bold size={17} />} {...cmd("bold")} active={s.bold} />
        <Btn icon={<Italic size={17} />} {...cmd("italic")} active={s.italic} />
        <Btn icon={<Underline size={17} />} {...cmd("underline")} active={s.underline} />
        <Drop
          label={
            <span className="tb-color">
              <Baseline size={17} />
              <i style={{ background: s.color ?? "#000" }} />
            </span>
          }
          title={t("Màu chữ")}
        >
          {(close) => (
            <ColorGrid
              value={s.color}
              noneLabel={t("Mặc định")}
              onPick={(color) => {
                (color ? c().setColor(color) : c().unsetColor()).run();
                close();
              }}
            />
          )}
        </Drop>
        <Drop
          label={
            <span className="tb-color">
              <Highlighter size={17} />
              <i style={{ background: s.highlight ?? "transparent" }} />
            </span>
          }
          title={t("Màu tô sáng")}
        >
          {(close) => (
            <ColorGrid
              value={s.highlight}
              onPick={(color) => {
                (color ? c().setHighlight({ color }) : c().unsetHighlight()).run();
                close();
              }}
            />
          )}
        </Drop>
      </ToolGroup>
      <ToolGroup rank={5}>
        <Btn icon={<Link size={17} />} title={tooltip("link")} active={s.link} onClick={onLink} />
        <Btn icon={<MessageSquarePlus size={17} />} title={tooltip("comment")} onClick={onComment} />
        <Btn icon={<ImageIcon size={17} />} title={t("Chèn ảnh")} onClick={onImage} />
        {s.table ? (
          <>
            <Drop label={<Table size={17} />} title={t("Bảng")} className="on" items={() => tableItems(editor, onTableProps)} />
            <Btn icon={<TableProperties size={17} />} title={t("Thuộc tính bảng")} onClick={onTableProps} />
          </>
        ) : (
          <Btn icon={<Table size={17} />} title={t("Chèn bảng")} onClick={() => c().insertTable({ rows: 3, cols: 3, withHeaderRow: false }).run()} />
        )}
      </ToolGroup>
      <ToolGroup rank={4}>
        <Btn icon={<AlignLeft size={17} />} {...cmd("alignLeft")} active={s.align === "left"} />
        <Btn icon={<AlignCenter size={17} />} {...cmd("alignCenter")} active={s.align === "center"} />
        <Btn icon={<AlignRight size={17} />} {...cmd("alignRight")} active={s.align === "right"} />
        <Btn icon={<AlignJustify size={17} />} {...cmd("alignJustify")} active={s.align === "justify"} />
        <Drop label={<UnfoldVertical size={17} />} title={t("Giãn dòng và đoạn")} items={() => spacingItems(editor, onSpacing)} />
      </ToolGroup>
      <ToolGroup rank={6}>
        <Btn icon={<ListChecks size={17} />} {...cmd("taskList")} active={s.task} />
        <Btn icon={<List size={17} />} {...cmd("bulletList")} active={s.bullet} />
        <Btn icon={<ListOrdered size={17} />} {...cmd("orderedList")} active={s.ordered} />
        <Btn icon={<IndentDecrease size={17} />} {...cmd("outdent")} />
        <Btn icon={<IndentIncrease size={17} />} {...cmd("indent")} />
      </ToolGroup>
      <ToolGroup rank={7}>
        <Btn icon={<RemoveFormatting size={17} />} {...cmd("clearFormatting")} />
      </ToolGroup>
    </Toolbar>
  );
}

/** The font size box: shows the size at the caret, takes a typed one. */
function SizeInput({ size, onSet }: { size: number; onSet: (pt: number) => void }) {
  const [text, setText] = useState(String(size));
  useEffect(() => setText(String(size)), [size]);
  const commit = () => {
    const n = parseFloat(text.replace(",", "."));
    if (Number.isFinite(n) && n > 0 && n !== size) onSet(n);
    else setText(String(size));
  };
  return (
    <input
      className="tb-size"
      aria-label={t("Cỡ chữ")}
      value={text}
      inputMode="numeric"
      onChange={(e) => setText(e.target.value)}
      onFocus={(e) => e.target.select()}
      onMouseDown={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          commit();
        } else if (e.key === "Escape") setText(String(size));
      }}
      onBlur={commit}
    />
  );
}
