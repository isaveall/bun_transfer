// Simple static file server for Tauri dev mode
import { serve } from 'bun';

serve({
  port: 1420,
  async fetch(req) {
    const path = new URL(req.url).pathname;
    const file = Bun.file(`./src${path === '/' ? '/index.html' : path}`);
    if (await file.exists()) {
      return new Response(file);
    }
    // Fallback to index.html for SPA-like behavior
    return new Response(Bun.file('./src/index.html'));
  },
});

console.log('Dev server running at http://localhost:1420');
