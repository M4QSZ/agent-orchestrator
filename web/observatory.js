import { bindLanguage, initialLanguage, translatePage } from "./locale.js";

translatePage(initialLanguage());
bindLanguage(translatePage);
