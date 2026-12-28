import type { Metadata } from 'next';
import './globals.css';
export const metadata: Metadata = {
  metadataBase: new URL(process.env.PINLER_PUBLIC_URL || 'https://app.pinler.com'),
  applicationName: 'Ever Pinler',
  title: { default: 'Ever Pinler', template: '%s · Ever Pinler' },
  description: 'Search and answer visibility research workspace'
};
export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
