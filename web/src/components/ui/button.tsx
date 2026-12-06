import { Button as ButtonPrimitive } from "@base-ui/react/button"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

const buttonVariants = cva(
  "tw:group/button tw:inline-flex tw:shrink-0 tw:items-center tw:justify-center tw:cursor-pointer tw:rounded-md tw:border tw:border-transparent tw:bg-clip-padding tw:font-medium tw:whitespace-nowrap tw:transition-all tw:outline-none tw:select-none tw:focus-visible:border-ring tw:focus-visible:ring-2 tw:focus-visible:ring-ring/30 tw:disabled:cursor-default tw:disabled:opacity-45 tw:aria-invalid:border-destructive tw:aria-invalid:ring-2 tw:aria-invalid:ring-destructive/20 tw:dark:aria-invalid:border-destructive/50 tw:dark:aria-invalid:ring-destructive/40 tw:[&_svg]:pointer-events-none tw:[&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default: "tw:bg-primary tw:text-primary-foreground tw:hover:bg-primary-hover tw:dark:hover:bg-primary/85",
        outline: "tw:border-input tw:bg-card tw:text-foreground tw:hover:bg-muted tw:aria-pressed:bg-muted",
        secondary: "tw:bg-secondary tw:text-secondary-foreground tw:hover:bg-toolbar-active",
        ghost: "tw:text-muted-foreground tw:hover:bg-muted tw:hover:text-foreground tw:aria-expanded:bg-muted tw:aria-expanded:text-foreground tw:aria-pressed:bg-muted tw:aria-pressed:text-foreground",
        destructive: "tw:bg-destructive tw:text-primary-foreground tw:hover:bg-destructive/85",
        toolbar: "tw:rounded-sm tw:text-toolbar-foreground tw:hover:bg-toolbar-active tw:aria-expanded:bg-toolbar-active tw:aria-pressed:bg-selected tw:aria-pressed:text-selected-foreground",
        link: "tw:text-primary tw:underline-offset-4 tw:hover:underline",
      },
      size: {
        default: "tw:h-8 tw:gap-1.5 tw:px-3 tw:text-[13px] tw:[&_svg:not([class*=size-])]:size-[15px]",
        sm: "tw:h-6 tw:gap-1 tw:px-2 tw:text-xs tw:[&_svg:not([class*=size-])]:size-3",
        "icon-lg": "tw:size-8 tw:[&_svg:not([class*=size-])]:size-4",
        icon: "tw:size-7 tw:[&_svg:not([class*=size-])]:size-4",
        toolbar: "tw:h-7 tw:min-w-7 tw:gap-0.5 tw:px-[5px] tw:text-[13px] tw:font-normal tw:[&_svg:not([class*=size-])]:size-4",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Button({
  className,
  variant = "default",
  size = "default",
  ...props
}: ButtonPrimitive.Props & VariantProps<typeof buttonVariants>) {
  return (
    <ButtonPrimitive
      data-slot="button"
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  )
}

export { Button, buttonVariants }
