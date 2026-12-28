import { createServer } from 'node:http';

// Stands in for the other sites' pages in the integrated browser run. The API keeps the path of the address it reads
// and drops the site, so these paths are the only pages that read; every other page answers 503 and stays unreadable,
// as it does without a stand-in.
const port = 14312;
const articlePath = '/salon-guides/best-booking-apps';

const article = '<!doctype html><html lang="en"><head><title>The 9 best salon booking apps</title>'
  + '<meta name="author" content="Dana Reyes"></head><body><nav><a href="/contact">Contact us</a></nav><article>'
  + '<h1>The 9 best salon booking apps</h1>'
  + '<p>We tested each app with a small salon team of four people over a busy month.</p>'
  + '<p>Know a tool we missed? Write to <a href="mailto:editor@reviews.example.org">the editor</a>.</p>'
  + '</article></body></html>';
const contact = '<!doctype html><html lang="en"><head><title>Contact us</title></head><body>'
  + '<p>Reach Dana at dana@reviews.example.org, or send tips to <a href="mailto:tips@reviews.example.org">our tips '
  + 'desk</a>.</p></body></html>';
const pages = new Map([[articlePath, article], ['/contact', contact]]);

const server = createServer((request, response) => {
  const path = new URL(request.url ?? '/', 'http://stand-in').pathname;
  const page = pages.get(path);
  if (!page) {
    response.writeHead(503, { 'content-type': 'text/plain' });
    response.end('Not served by the stand-in.');
    return;
  }
  response.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
  response.end(page);
});

server.listen(port, '127.0.0.1');
