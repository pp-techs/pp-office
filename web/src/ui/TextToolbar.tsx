import { useEditorState, type Editor } from "@tiptap/react";
import {
  AlignCenter,
  AlignJustify,
  AlignLeft,
  AlignRight,
  Baseline,
  Bold,
  Code,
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
  Printer,
  Quote,
  Redo2,
  RemoveFormatting,
  SquareCode,
  Strikethrough,
  Table,
  Underline,
  Undo2,
} from "lucide-react";
import { clearFormatting } from "../text/keys";
import { Btn, ColorGrid, Drop, type MenuItem } from "./kit";

const STYLES: { label: string; level: number }[] = [
  { label: "Văn bản thường", level: 0 },
  { label: "Tiêu đề 1", level: 1 },
  { label: "Tiêu đề 2", level: 2 },
  { label: "Tiêu đề 3", level: 3 },
  { label: "Tiêu đề 4", level: 4 },
];

export function TextToolbar({ editor, onLink, onImage, onComment }: { editor: Editor; onLink: () => void; onImage: () => void; onComment: () => void }) {
  const s = useEditorState({
    editor,
    selector: ({ editor: e }) => ({
      bold: e.isActive("bold"),
      italic: e.isActive("italic"),
      underline: e.isActive("underline"),
      strike: e.isActive("strike"),
      code: e.isActive("code"),
      link: e.isActive("link"),
      level: ([1, 2, 3, 4, 5, 6].find((l) => e.isActive("heading", { level: l })) ?? 0) as number,
      align: (["center", "right", "justify"].find((a) => e.isActive({ textAlign: a })) ?? "left") as string,
      bullet: e.isActive("bulletList"),
      ordered: e.isActive("orderedList"),
      task: e.isActive("taskList"),
      quote: e.isActive("blockquote"),
      codeBlock: e.isActive("codeBlock"),
      table: e.isActive("table"),
      color: (e.getAttributes("textStyle").color as string | undefined) ?? null,
      highlight: (e.getAttributes("highlight").color as string | undefined) ?? null,
      canUndo: e.can().undo(),
      canRedo: e.can().redo(),
      canSink: e.can().sinkListItem("listItem") || e.can().sinkListItem("taskItem"),
      canLift: e.can().liftListItem("listItem") || e.can().liftListItem("taskItem"),
    }),
  });
  const c = () => editor.chain().focus();
  const styleLabel = STYLES.find((x) => x.level === s.level)?.label ?? `Tiêu đề ${s.level}`;
  const tableItems: MenuItem[] = [
    { label: "Thêm hàng phía trên", onClick: () => c().addRowBefore().run() },
    { label: "Thêm hàng phía dưới", onClick: () => c().addRowAfter().run() },
    { label: "Thêm cột bên trái", onClick: () => c().addColumnBefore().run() },
    { label: "Thêm cột bên phải", onClick: () => c().addColumnAfter().run() },
    "sep",
    { label: "Gộp hoặc tách ô", onClick: () => c().mergeOrSplit().run() },
    { label: "Bật/tắt hàng tiêu đề", onClick: () => c().toggleHeaderRow().run() },
    "sep",
    { label: "Xoá hàng", onClick: () => c().deleteRow().run() },
    { label: "Xoá cột", onClick: () => c().deleteColumn().run() },
    { label: "Xoá bảng", danger: true, onClick: () => c().deleteTable().run() },
  ];

  return (
    <div className="toolbar" role="toolbar" aria-label="Định dạng">
      <Btn icon={<Undo2 size={17} />} title="Hoàn tác (Ctrl+Z)" disabled={!s.canUndo} onClick={() => c().undo().run()} />
      <Btn icon={<Redo2 size={17} />} title="Làm lại (Ctrl+Shift+Z)" disabled={!s.canRedo} onClick={() => c().redo().run()} />
      <Btn icon={<Printer size={17} />} title="In (Ctrl+P)" onClick={() => window.print()} />
      <span className="tb-sep" />
      <Drop
        label={styleLabel}
        title="Kiểu đoạn"
        className="wide doc-style"
        items={STYLES.map((x) => ({
          label: x.label,
          checked: s.level === x.level,
          onClick: () => (x.level === 0 ? c().setParagraph().run() : c().setHeading({ level: x.level as 1 | 2 | 3 | 4 }).run()),
        }))}
      />
      <span className="tb-sep" />
      <Btn icon={<Bold size={17} />} title="In đậm (Ctrl+B)" active={s.bold} onClick={() => c().toggleBold().run()} />
      <Btn icon={<Italic size={17} />} title="In nghiêng (Ctrl+I)" active={s.italic} onClick={() => c().toggleItalic().run()} />
      <Btn icon={<Underline size={17} />} title="Gạch chân (Ctrl+U)" active={s.underline} onClick={() => c().toggleUnderline().run()} />
      <Btn icon={<Strikethrough size={17} />} title="Gạch ngang (Ctrl+Shift+S)" active={s.strike} onClick={() => c().toggleStrike().run()} />
      <Btn icon={<Code size={17} />} title="Mã trong dòng (Ctrl+E)" active={s.code} onClick={() => c().toggleCode().run()} />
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
        <Drop label={<Table size={17} />} title="Bảng" className="on" items={tableItems} />
      ) : (
        <Btn icon={<Table size={17} />} title="Chèn bảng" onClick={() => c().insertTable({ rows: 3, cols: 3, withHeaderRow: false }).run()} />
      )}
      <span className="tb-sep" />
      <Btn icon={<AlignLeft size={17} />} title="Căn trái" active={s.align === "left"} onClick={() => c().setTextAlign("left").run()} />
      <Btn icon={<AlignCenter size={17} />} title="Căn giữa" active={s.align === "center"} onClick={() => c().setTextAlign("center").run()} />
      <Btn icon={<AlignRight size={17} />} title="Căn phải" active={s.align === "right"} onClick={() => c().setTextAlign("right").run()} />
      <Btn icon={<AlignJustify size={17} />} title="Căn đều" active={s.align === "justify"} onClick={() => c().setTextAlign("justify").run()} />
      <span className="tb-sep" />
      <Btn icon={<List size={17} />} title="Danh sách dấu đầu dòng" active={s.bullet} onClick={() => c().toggleBulletList().run()} />
      <Btn icon={<ListOrdered size={17} />} title="Danh sách đánh số" active={s.ordered} onClick={() => c().toggleOrderedList().run()} />
      <Btn icon={<ListChecks size={17} />} title="Danh sách việc cần làm" active={s.task} onClick={() => c().toggleTaskList().run()} />
      <Btn
        icon={<IndentDecrease size={17} />}
        title="Giảm thụt lề"
        disabled={!s.canLift}
        onClick={() => (editor.can().liftListItem("taskItem") ? c().liftListItem("taskItem") : c().liftListItem("listItem")).run()}
      />
      <Btn
        icon={<IndentIncrease size={17} />}
        title="Tăng thụt lề"
        disabled={!s.canSink}
        onClick={() => (editor.can().sinkListItem("taskItem") ? c().sinkListItem("taskItem") : c().sinkListItem("listItem")).run()}
      />
      <span className="tb-sep" />
      <Btn icon={<Quote size={17} />} title="Trích dẫn" active={s.quote} onClick={() => c().toggleBlockquote().run()} />
      <Btn icon={<SquareCode size={17} />} title="Khối mã" active={s.codeBlock} onClick={() => c().toggleCodeBlock().run()} />
      <Btn icon={<Minus size={17} />} title="Đường kẻ ngang" onClick={() => c().setHorizontalRule().run()} />
      <Btn icon={<RemoveFormatting size={17} />} title="Xoá định dạng" onClick={() => clearFormatting(editor)} />
    </div>
  );
}
