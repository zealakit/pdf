"use client";

import {
  Children,
  cloneElement,
  isValidElement,
  type ReactElement,
  type ReactNode,
  type Ref,
} from "react";
import { PdfError } from "@zealakit/pdf";

export type SlotProps = Record<string, unknown> & {
  readonly asChild?: boolean | undefined;
  readonly defaultTag: "div" | "button" | "nav" | "aside";
  readonly onNode?: ((value: HTMLElement | null) => void) | undefined;
  readonly slotRole?: string | undefined;
  readonly children?: ReactNode | undefined;
};

export function Slot({
  asChild,
  defaultTag,
  onNode,
  slotRole,
  children,
  ...rest
}: SlotProps): ReactElement {
  const roleVal = (rest["role"] as string | undefined) ?? slotRole;
  const baseProps: Record<string, unknown> =
    roleVal !== undefined ? { ...rest, role: roleVal } : { ...rest };

  if (asChild === true) {
    const child = Children.only(children);
    if (!isValidElement(child)) {
      throw new PdfError(
        "PDF6002_INVALID_AS_CHILD",
        "ui",
        "asChild requires a single valid React element child.",
        false,
      );
    }
    const childProps = child.props as Record<string, unknown>;
    const mergedProps: Record<string, unknown> = {
      ...baseProps,
      ...childProps,
      ref: (node: unknown) => {
        onNode?.(node instanceof HTMLElement ? node : null);
        const cr = childProps["ref"] as Ref<unknown> | undefined;
        if (typeof cr === "function") {
          cr(node);
        } else if (cr !== undefined && cr !== null && typeof cr === "object") {
          (cr as { current: unknown }).current = node;
        }
      },
    };
    if (baseProps["data-slot"] !== undefined) {
      mergedProps["data-slot"] = baseProps["data-slot"];
    }
    for (const key of Object.keys(baseProps)) {
      if (
        /^on[A-Z]/.test(key) &&
        typeof baseProps[key] === "function" &&
        typeof childProps[key] === "function"
      ) {
        const baseFn = baseProps[key] as (...args: unknown[]) => unknown;
        const childFn = childProps[key] as (...args: unknown[]) => unknown;
        mergedProps[key] = (...args: unknown[]) => {
          childFn(...args);
          baseFn(...args);
        };
      }
    }
    return cloneElement(child, mergedProps);
  }
  const Tag = defaultTag;
  return (
    <Tag
      {...baseProps}
      ref={
        onNode
          ? (node: HTMLElement | null) => {
              onNode(node);
            }
          : undefined
      }
    >
      {children}
    </Tag>
  );
}
