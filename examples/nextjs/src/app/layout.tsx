import "./styles.css";
import type { ReactNode } from "react";

export const metadata = {
  title: "@zealakit/pdf — Next.js App Router Workbench",
};

export default function RootLayout({
  children,
}: {
  readonly children: ReactNode;
}) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
