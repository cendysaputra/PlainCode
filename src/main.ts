const app = document.querySelector<HTMLDivElement>("#app");

if (app) {
  app.innerHTML = `
    <main class="flex flex-1 flex-col items-center justify-center gap-2 p-6 text-center">
      <h1 class="text-lg font-semibold">PlainCode</h1>
      <p class="text-slate-500 dark:text-slate-400">
        Pilih kode di aplikasi mana saja, lalu tekan <kbd class="font-mono">Ctrl+Alt+E</kbd>.
      </p>
    </main>
  `;
}
