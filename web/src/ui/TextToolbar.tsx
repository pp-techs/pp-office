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
import { currentSize, DEFAULT_FONT, FONTS, setSize, stepSize } from "../text/format";
import { clearFormatting } from "../text/keys";
import { copyFormat, pasteFormat, type CopiedFormat } from "../text/paint";
import { Btn, ColorGrid, Drop } from "./kit";
import { headingLevel, spacingItems, STYLES, styleItems, tableItems, ZOOMS } from "./TextMenus";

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
    <div className="toolbar" role="toolbar" aria-label="Định dạng">
      <Btn icon={<Undo2 size={17} />} title="Hoàn tác (Ctrl+Z)" disabled={!s.canUndo} onClick={() => c().undo().run()} />
      <Btn icon={<Redo2 size={17} />} title="Làm lại (Ctrl+Y)" disabled={!s.canRedo} onClick={() => c().redo().run()} />
      <Btn icon={<Printer size={17} />} title="In (Ctrl+P)" onClick={() => window.print()} />
      <Btn icon={<PaintRoller size={17} />} title="Sao chép định dạng" active={!!paint} onClick={() => setPaint(paint ? null : copyFormat(editor))} />
      <Drop label={<>{zoom}%<ChevronDown size={14} /></>} title="Thu phóng" className="wide" items={() => ZOOMS.map((z) => ({ label: `${z}%`, checked: z === zoom, onClick: () => setZoom(z) }))} />
      <span className="tb-sep" />
      <Drop label={<>{styleLabel}<ChevronDown size={14} /></>} title="Kiểu đoạn" className="wide doc-style" items={() => styleItems(editor)} />
      <span className="tb-sep" />
      <Drop
        label={<><span className="doc-font-name">{s.font}</span><ChevronDown size={14} /></>}
        title="Phông chữ"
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
      <span className="tb-sep" />
      <Btn icon={<Minus size={15} />} title="Giảm cỡ chữ (Ctrl+Shift+,)" onClick={() => stepSize(editor, -1)} />
      <SizeInput size={s.size} onSet={(pt) => setSize(editor, pt)} />
      <Btn icon={<Plus size={15} />} title="Tăng cỡ chữ (Ctrl+Shift+.)" onClick={() => stepSize(editor, 1)} />
      <span className="tb-sep" />
      <Btn icon={<Bold size={17} />} title="In đậm (Ctrl+B)" active={s.bold} onClick={() => c().toggleBold().run()} />
      <Btn icon={<Italic size={17} />} title="In nghiêng (Ctrl+I)" active={s.italic} onClick={() => c().toggleItalic().run()} />
      <Btn icon={<Underline size={17} />} title="Gạch chân (Ctrl+U)" active={s.underline} onClick={() => c().toggleUnderline().run()} />
      <Drop
        label={
          <span className="tb-color">
            <Baseline size={17} />
            <i style={{ background: s.color ?? "#000" }} />
          </span>
        }
        title="Màu chữ"
      >
        {(close) => (
          <ColorGrid
            value={s.color}
            noneLabel="Mặc định"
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
        title="Màu tô sáng"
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
      <span className="tb-sep" />
      <Btn icon={<Link size={17} />} title="Liên kết (Ctrl+K)" active={s.link} onClick={onLink} />
      <Btn icon={<MessageSquarePlus size={17} />} title="Nhận xét (Ctrl+Alt+M)" onClick={onComment} />
      <Btn icon={<ImageIcon size={17} />} title="Chèn ảnh" onClick={onImage} />
      {s.table ? (
        <>
          <Drop label={<Table size={17} />} title="Bảng" className="on" items={() => tableItems(editor, onTableProps)} />
          <Btn icon={<TableProperties size={17} />} title="Thuộc tính bảng" onClick={onTableProps} />
        </>
      ) : (
        <Btn icon={<Table size={17} />} title="Chèn bảng" onClick={() => c().insertTable({ rows: 3, cols: 3, withHeaderRow: false }).run()} />
      )}
      <span className="tb-sep" />
      <Btn icon={<AlignLeft size={17} />} title="Căn trái (Ctrl+Shift+L)" active={s.align === "left"} onClick={() => c().setTextAlign("left").run()} />
      <Btn icon={<AlignCenter size={17} />} title="Căn giữa (Ctrl+Shift+E)" active={s.align === "center"} onClick={() => c().setTextAlign("center").run()} />
      <Btn icon={<AlignRight size={17} />} title="Căn phải (Ctrl+Shift+R)" active={s.align === "right"} onClick={() => c().setTextAlign("right").run()} />
      <Btn icon={<AlignJustify size={17} />} title="Căn đều (Ctrl+Shift+J)" active={s.align === "justify"} onClick={() => c().setTextAlign("justify").run()} />
      <Drop label={<UnfoldVertical size={17} />} title="Giãn dòng và đoạn" items={() => spacingItems(editor, onSpacing)} />
      <span className="tb-sep" />
      <Btn icon={<ListChecks size={17} />} title="Danh sách việc cần làm (Ctrl+Shift+9)" active={s.task} onClick={() => c().toggleTaskList().run()} />
      <Btn icon={<List size={17} />} title="Danh sách dấu đầu dòng (Ctrl+Shift+8)" active={s.bullet} onClick={() => c().toggleBulletList().run()} />
      <Btn icon={<ListOrdered size={17} />} title="Danh sách đánh số (Ctrl+Shift+7)" active={s.ordered} onClick={() => c().toggleOrderedList().run()} />
      <Btn icon={<IndentDecrease size={17} />} title="Giảm thụt lề (Ctrl+[)" onClick={() => c().indent(-1).run()} />
      <Btn icon={<IndentIncrease size={17} />} title="Tăng thụt lề (Ctrl+])" onClick={() => c().indent(1).run()} />
      <span className="tb-sep" />
      <Btn icon={<RemoveFormatting size={17} />} title="Xoá định dạng (Ctrl+\)" onClick={() => clearFormatting(editor)} />
    </div>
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
      aria-label="Cỡ chữ"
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
