import * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "../../lib/utils";

const badgeVariants = cva(
  "inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[10px] font-semibold transition-colors select-none shrink-0",
  {
    variants: {
      variant: {
        default:
          "border-[var(--border-strong)] bg-[var(--text-primary)] text-[var(--bg-app)]",
        brand:
          "border-[#cf6613]/30 bg-[#cf6613]/15 text-[#cf6613]",
        secondary:
          "border-[var(--border-color)] bg-[var(--bg-hover)] text-[var(--text-primary)]",
        destructive:
          "border-rose-600 bg-rose-600 text-white",
        danger:
          "border-rose-500/30 bg-rose-500/15 text-rose-400",
        outline:
          "border-[var(--border-strong)] bg-[var(--bg-card)] text-[var(--text-secondary)]",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  }
);

export interface BadgeProps
  extends React.HTMLAttributes<HTMLSpanElement>,
    VariantProps<typeof badgeVariants> {}

function Badge({ className, variant = "default", ...props }: BadgeProps) {
  return (
    <span
      className={cn(badgeVariants({ variant }), className)}
      {...props}
    />
  );
}

export { Badge, badgeVariants };

