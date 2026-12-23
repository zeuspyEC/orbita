/** La hora, para lo que cambia con solo pasar el tiempo. */
export const reloj = $state({ ahora: Date.now() });
setInterval(() => (reloj.ahora = Date.now()), 30_000);
