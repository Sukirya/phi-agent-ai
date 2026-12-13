import type { JSX } from "solid-js";

export {
  ArrowDown as IconArrowDown,
  ArrowUp as IconArrowUp,
  Brain as IconBrain,
  Check as IconCheck,
  ChevronDown as IconChevronDown,
  ChevronLeft as IconChevronLeft,
  ChevronRight as IconChevronRight,
  CircleAlert as IconAlert,
  Copy as IconCopy,
  CornerDownLeft as IconEnter,
  Cpu as IconCpu,
  Database as IconDatabase,
  Ellipsis as IconEllipsis,
  Eye as IconEye,
  EyeOff as IconEyeOff,
  File as IconFile,
  FilePen as IconFilePen,
  FileSearch as IconFileSearch,
  FileText as IconFileText,
  Folder as IconFolder,
  FolderOpen as IconFolderOpen,
  Gavel as IconGavel,
  Globe as IconGlobe,
  HardDrive as IconHardDrive,
  Image as IconImage,
  ImageOff as IconImageOff,
  Info as IconInfo,
  KeyRound as IconKey,
  Languages as IconLanguages,
  Layers as IconLayers,
  PanelLeftClose as IconPanelClose,
  PanelLeftOpen as IconPanelOpen,
  Pencil as IconPencil,
  Plug as IconPlug,
  Plus as IconPlus,
  RefreshCw as IconRefresh,
  Search as IconSearch,
  Server as IconServer,
  Settings as IconSettings,
  ShieldAlert as IconShieldAlert,
  ShieldCheck as IconShieldCheck,
  Sparkles as IconSparkles,
  Square as IconSquare,
  SquarePen as IconCompose,
  Star as IconStar,
  SunMoon as IconAppearance,
  Terminal as IconTerminal,
  Text as IconText,
  Trash2 as IconTrash,
  Type as IconType,
  Users as IconUsers,
  Wind as IconMotion,
  X as IconX,
} from "lucide-solid";

type SvgProps = JSX.SvgSVGAttributes<SVGSVGElement>;

function glyph(props: SvgProps, children: JSX.Element) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      class="lucide"
      {...props}
    >
      {children}
    </svg>
  );
}

export function IconDrawer(props: SvgProps) {
  return glyph(
    props,
    <>
      <path d="M4 8.5h16" />
      <path d="M4 15.5h10" />
    </>,
  );
}

export function IconPhi(props: SvgProps) {
  return glyph(
    props,
    <>
      <ellipse cx="12" cy="12" rx="6.5" ry="4.75" />
      <path d="M12 3.5v17" />
    </>,
  );
}

export function CaptionGlyph(props: { kind: "minimize" | "maximize" | "restore" | "close" }) {
  return (
    <svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true" class="caption-glyph">
      {props.kind === "minimize" && <path d="M0 5h10" />}
      {props.kind === "maximize" && <rect x="0.5" y="0.5" width="9" height="9" rx="1" />}
      {props.kind === "restore" && (
        <>
          <rect x="0.5" y="2.5" width="7" height="7" rx="0.8" />
          <path d="M2.5 2.5V1.2A0.7 0.7 0 0 1 3.2 0.5h5.6a0.7 0.7 0 0 1 0.7 0.7v5.6a0.7 0.7 0 0 1-0.7 0.7H7.5" />
        </>
      )}
      {props.kind === "close" && <path d="M0.5 0.5l9 9M9.5 0.5l-9 9" />}
    </svg>
  );
}
