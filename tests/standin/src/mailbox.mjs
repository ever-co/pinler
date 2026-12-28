// SPDX-License-Identifier: Apache-2.0
import { createServer } from 'node:net';

function decodeQuotedPrintable(text) {
  const joined = text.replace(/=\r?\n/g, '');
  const bytes = joined.replace(/=([\da-f]{2})/gi, (_, hex) => String.fromCharCode(parseInt(hex, 16)));
  return Buffer.from(bytes, 'latin1').toString('utf8');
}

// Takes every mail and keeps it in memory. It speaks just enough SMTP for a client that sends plain text.
export function createMailbox() {
  const messages = [];
  const server = createServer((socket) => {
    socket.setEncoding('latin1');
    socket.on('error', () => socket.destroy());
    socket.write('220 localhost ESMTP\r\n');
    let pending = '';
    let envelope = { from: '', to: [] };
    let lines = null;
    const answer = (text) => socket.write(text + '\r\n');

    function finishMessage() {
      const raw = lines.join('\n');
      messages.push({ ...envelope, receivedAt: new Date().toISOString(), raw, text: decodeQuotedPrintable(raw) });
      envelope = { from: '', to: [] };
      lines = null;
      answer('250 queued');
    }

    function command(line) {
      if (line.startsWith('EHLO ')) return answer('250-localhost\r\n250 8BITMIME');
      if (line === 'QUIT') return socket.end('221 bye\r\n');
      if (line === 'DATA') {
        lines = [];
        return answer('354 send mail');
      }
      const address = line.match(/<([^>]*)>/)?.[1] ?? '';
      if (line.startsWith('MAIL FROM:')) envelope.from = address;
      if (line.startsWith('RCPT TO:')) envelope.to.push(address);
      return answer('250 ok');
    }

    function take(line) {
      if (lines === null) return command(line);
      if (line === '.') return finishMessage();
      const unstuffed = line.startsWith('..') ? line.slice(1) : line;
      lines.push(unstuffed);
    }

    socket.on('data', (chunk) => {
      pending += chunk;
      const complete = pending.split('\r\n');
      pending = complete.pop();
      complete.forEach(take);
    });
  });
  return { messages, server };
}
