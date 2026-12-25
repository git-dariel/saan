import { forwardRef, type SelectHTMLAttributes } from "react";
import { ChevronDown } from "lucide-react";
import { cn } from "@/lib/utils";

export const Select = forwardRef<
  HTMLSelectElement,
  SelectHTMLAttributes<HTMLSelectElement>
>(function Select({ className, children, ...props }, ref) {
  return (
    <div className="relative">
      <select
        ref={ref}
        className={cn(
          "xp-field h-8 w-full cursor-pointer appearance-none py-1 pr-8 pl-2.5 text-xs disabled:cursor-not-allowed disabled:opacity-50",
          className,
        )}
        {...props}
      >
        {children}
      </select>
      <span
        aria-hidden="true"
        className="xp-select-cap pointer-events-none absolute top-[1px] right-[1px] bottom-[1px] flex w-6 items-center justify-center rounded-r-[1px]"
      >
        <ChevronDown className="h-3.5 w-3.5" />
      </span>
    </div>
  );
});
