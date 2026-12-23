import { mount } from "svelte";
import App from "./App.svelte";
import { aplicarTema } from "./tema";
import "./estilo.css";

aplicarTema();
mount(App, { target: document.body });
