import type { ButtonHTMLAttributes } from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "@/lib/utils";

const buttonVariants = cva(
  "inline-flex items-center justify-center gap-1.5 whitespace-nowrap text-xs font-medium transition-shadow duration-100 disabled:pointer-events-none disabled:opacity-50 cursor-pointer select-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        primary: "xp-btn-primary font-semibold",
        secondary: "xp-btn",
        outline: "xp-btn",
        ghost:
          "rounded-[3px] border border-transparent bg-transparent text-foreground hover:border-border hover:bg-surface-hover/80",
        danger: "xp-btn-danger font-semibold",
      },
      size: {
        sm: "h-7 px-2.5 text-xs",
        md: "h-8 px-3.5 text-xs",
        lg: "h-9 px-4 text-sm",
        icon: "h-7 w-7 p-0",
      },
    },
    defaultVariants: {
      variant: "primary",
      size: "md",
    },
  },
);

export interface ButtonProps
  extends
    ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof buttonVariants> {}

export function Button({
  className,
  variant,
  size,
  type = "button",
  ...props
}: ButtonProps) {
  return (
    <button
      type={type}
      className={cn(buttonVariants({ variant, size }), className)}
      {...props}
    />
  );
}
