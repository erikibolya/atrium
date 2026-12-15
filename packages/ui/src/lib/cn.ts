import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

/** Composes conditional class names and merges conflicting Tailwind utilities. */
export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}
