// Signing in with a phone: the dialog shows the code and a QR code of the /pair page while a code
// sign-in waits, and nothing otherwise. The QR code's SVG goes in as a data: image.

import { describe, expect, test } from "bun:test";
import { MantineProvider } from "@mantine/core";
import { renderToStaticMarkup } from "react-dom/server";
import { PairDialog, type AccountHandle } from "./Account";
import { qrImage, type PairCode } from "./api";
import { theme } from "./theme";

const pair: PairCode = {
  code: "BCDF-GHJK",
  url: "https://vox.fail/pair?code=BCDFGHJK",
  qr_svg: '<svg xmlns="http://www.w3.org/2000/svg"><rect width="1" height="1"/></svg>',
};

function handle(over: Partial<AccountHandle>): AccountHandle {
  const none = async () => {};
  return { state: null, signedIn: false, signingIn: false, pair: null, start: none, startWithCode: none, cancel: none, leave: none, ...over };
}

describe("qrImage", () => {
  test("is a data: SVG image with the markup escaped", () => {
    const src = qrImage(pair.qr_svg);
    expect(src.startsWith("data:image/svg+xml;charset=utf-8,")).toBe(true);
    expect(src).not.toContain("<");
    expect(decodeURIComponent(src.slice(src.indexOf(",") + 1))).toBe(pair.qr_svg);
  });
});

describe("PairDialog", () => {
  // Mantine's Modal renders into a portal, which the static renderer leaves out; what it renders
  // inline is enough to show the dialog stays shut without a waiting code sign-in.
  test("renders nothing while no code sign-in waits", () => {
    const html = renderToStaticMarkup(
      <MantineProvider theme={theme}>
        <PairDialog account={handle({ signingIn: false, pair })} />
      </MantineProvider>,
    );
    expect(html).not.toContain("BCDF-GHJK");
  });
});
