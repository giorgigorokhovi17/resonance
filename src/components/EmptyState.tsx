import type { ReactNode } from "react";

export function EmptyState({ icon, title, body, action }: { icon: ReactNode; title: string; body?: string; action?: ReactNode }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 px-8 text-center animate-in mobile:justify-center-safe mobile:overflow-y-auto mobile:py-4">
      <div className="mb-1 flex h-16 w-16 shrink-0 items-center justify-center rounded-2xl bg-panel text-faint ring-1 ring-line mobile:rounded-3xl mobile:bg-accent/10 mobile:text-accent mobile:ring-accent/20">{icon}</div>
      <h2 className="max-w-full text-[17px] font-semibold [overflow-wrap:anywhere] mobile:text-[23px] mobile:font-bold mobile:tracking-tight">{title}</h2>
      {body && <p className="max-w-md text-[13px] leading-relaxed text-muted">{body}</p>}
      {action && <div className="mt-2">{action}</div>}
    </div>
  );
}

export function PrimaryButton({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <button
      onClick={onClick}
      className="accent-gradient inline-flex items-center gap-2 rounded-full px-5 py-2 text-[13px] font-semibold text-on-accent shadow-md transition-transform hover:scale-[1.03] active:scale-[0.98] mobile:min-h-11"
    >
      {children}
    </button>
  );
}

export function SecondaryButton({
  children,
  onClick,
  title,
}: {
  children: ReactNode;
  onClick: (e: React.MouseEvent<HTMLButtonElement>) => void;
  title?: string;
}) {
  return (
    <button
      onClick={onClick}
      title={title}
      className="inline-flex items-center gap-2 rounded-full px-4 py-2 text-[13px] font-medium text-fg ring-1 ring-line transition-colors hover:bg-hover mobile:min-h-11 mobile:bg-hover"
    >
      {children}
    </button>
  );
}
