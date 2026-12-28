// SPDX-License-Identifier: Apache-2.0
//! A mini-tool: the page it runs in, and the frame that shows it in an article.

use crate::article::Tool;
use crate::html::escape_html;

/// What the page of a mini-tool may do: run its own script and style, and show pictures and fonts it carries itself. No
/// network, no outside file, no form target, so it works only with what a visitor types into it.
///
/// Reading a text as code gives a script nothing an inline script does not have already, and lets a calculator read an
/// expression. The policy does not stop the script from sending its own frame to another address.
pub const TOOL_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'; style-src 'unsafe-inline'; \
     img-src data:; font-src data:; form-action 'none'; base-uri 'none'";

/// The first script of the page. The old page had none.
///
/// - A site that keeps the frame and drops its `sandbox` would run the tool with the rights of the site. Only a page
///   in a sandbox has the origin `null`, so in any other one nothing after this line becomes a part of the page.
/// - The policy above does not cover connections from browser to browser, so the page has none. A script that is out to
///   get one can still open a frame of its own and take it from there.
pub(crate) const TOOL_GUARD: &str = "<script>if(self.origin!==\"null\"){document.documentElement.remove();document.write(\"<plaintext>\")}\
     for(const name of [\"RTCPeerConnection\",\"webkitRTCPeerConnection\"])\
     Object.defineProperty(self,name,{value:undefined,writable:false,configurable:false})</script>";

/// The page a mini-tool runs in. Its policy and its guard come first in the head, so nothing of the tool can come
/// before them.
#[must_use]
pub fn tool_page(html: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" \
         content=\"{TOOL_POLICY}\">{TOOL_GUARD}<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"></head>\
         <body>{html}</body></html>"
    )
}

/// What an attribute of the frame holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FrameValue {
    Text(String),
    Number(u32),
}

/// The attributes of the frame, in the order every output writes them. The frame has no origin of its own site, so the
/// tool reaches neither the cookies nor the page around it, and it opens no form, window or dialog. It cannot send the
/// page around it to another address, but it can send itself there, with what a visitor typed into it. So a tool needs
/// the same trust as the article it stands in.
pub(crate) fn frame_attributes(tool: &Tool) -> [(&'static str, FrameValue); 7] {
    let text = |value: &str| FrameValue::Text(value.to_owned());
    [
        ("sandbox", text("allow-scripts")),
        ("srcdoc", FrameValue::Text(tool_page(&tool.html))),
        ("title", text(&tool.title)),
        ("width", text("100%")),
        ("height", FrameValue::Number(tool.height)),
        ("loading", text("lazy")),
        ("referrerpolicy", text("no-referrer")),
    ]
}

/// The frame of a mini-tool as it stands in the HTML of an article, with a line end behind it.
#[must_use]
pub fn tool_frame(tool: &Tool) -> String {
    let attributes = frame_attributes(tool).map(|(name, value)| match value {
        FrameValue::Text(text) => format!("{name}=\"{}\"", escape_html(&text)),
        FrameValue::Number(number) => format!("{name}=\"{number}\""),
    });
    format!(
        "<figure class=\"pinler-tool\"><iframe {}></iframe></figure>\n",
        attributes.join(" ")
    )
}
