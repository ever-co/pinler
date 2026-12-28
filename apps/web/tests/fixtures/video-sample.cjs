// Offline video reading for the integrated browser suite. Every YouTube address reads as the same sample video.
const said = 'Welcome back. Today we talk about no-shows. We ask for ten pounds at booking, and our empty chairs went '
  + 'from one in eight to one in forty.';

function videoId(address) {
  if (!URL.canParse(address)) return null;
  const url = new URL(address);
  if (url.hostname === 'youtu.be') return url.pathname.slice(1);
  return url.searchParams.get('v');
}

module.exports = {
  version: 1, id: 'video-sample', name: 'Sample videos', configured: () => true,
  operations: {
    transcript: { description: 'Read a sample video', metered: false, fields: [
      { name: 'video', label: 'YouTube video address', type: 'text', required: true },
    ] },
  },
  async run(_capability, input) {
    const id = videoId(String(input.video ?? '').trim());
    if (!id) throw new Error('Paste the address of a YouTube video, such as https://www.youtube.com/watch?v=...');
    return { observations: [
      { kind: 'video-transcript', label: 'How salons stopped no-shows', value: said.split(' ').length,
        url: 'https://www.youtube.com/watch?v=' + id,
        details: { videoId: id, channel: 'Salon Owners Club', language: 'en', text: said, truncated: false } },
    ], recommendations: [] };
  },
};
