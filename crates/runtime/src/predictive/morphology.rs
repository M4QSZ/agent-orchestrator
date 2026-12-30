//! Morfología e inflexión verbal activa bilingüe (ES / EN) para texto predictivo Stage 0.
//!
//! cockpit-size: Static ES/EN verb conjugation tables and zero-alloc inflection helpers kept together for fast lookup.
//!
//! - 100% local, determinista, `$0`, 0 heap allocations en consultas de tabla.
//! - Expone:
//!   - [`inflect_partial_verb`]: completa el sufijo verbal exacto según `(prev2, prev1)`
//!     (p. ej. `está corr` -> `iendo`, `para que corr` -> `a`, `ha rot` -> `o`,
//!     `is run` -> `ning`, `has brok` -> `en`, `it compil` -> `es`).
//!   - [`lemmatize_verb`]: mapea formas flexionadas conocidas ES/EN a su lema canónico.
//!   - [`verb_forms_for_lemma`]: devuelve hasta 6 formas flexionadas de un lema para
//!     backoff O(k) en Markov personal.
//!   - Predicados ligeros de POS verbal para `spanish_grammar.rs`.

use crate::autocomplete_usage::fold_spanish;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EsVerb {
    pub lemma: &'static str,
    pub gerund: &'static str,
    pub participle: &'static str,
    pub subj_3sg: &'static str,
    pub ind_3sg: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnVerb {
    pub base: &'static str,
    pub ing: &'static str,
    pub participle: &'static str,
    pub third_sg: &'static str,
    /// Forma pasada irregular distinta del participio (p. ej. `ran`, `broke`, `wrote`).
    pub past_only: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetForm {
    EsGerund,
    EsParticiple,
    EsInf,
    EsSubj,
    EnIng,
    EnParticiple,
    EnBase,
    EnThirdSg,
}

/// ~125 verbos españoles núcleo (desarrollo + conversación diaria).
pub const ES_VERBS: &[EsVerb] = &[
    EsVerb { lemma: "abrir", gerund: "abriendo", participle: "abierto", subj_3sg: "abra", ind_3sg: "abre" },
    EsVerb { lemma: "acabar", gerund: "acabando", participle: "acabado", subj_3sg: "acabe", ind_3sg: "acaba" },
    EsVerb { lemma: "aceptar", gerund: "aceptando", participle: "aceptado", subj_3sg: "acepte", ind_3sg: "acepta" },
    EsVerb { lemma: "activar", gerund: "activando", participle: "activado", subj_3sg: "active", ind_3sg: "activa" },
    EsVerb { lemma: "actualizar", gerund: "actualizando", participle: "actualizado", subj_3sg: "actualice", ind_3sg: "actualiza" },
    EsVerb { lemma: "adaptar", gerund: "adaptando", participle: "adaptado", subj_3sg: "adapte", ind_3sg: "adapta" },
    EsVerb { lemma: "agregar", gerund: "agregando", participle: "agregado", subj_3sg: "agregue", ind_3sg: "agrega" },
    EsVerb { lemma: "ajustar", gerund: "ajustando", participle: "ajustado", subj_3sg: "ajuste", ind_3sg: "ajusta" },
    EsVerb { lemma: "analizar", gerund: "analizando", participle: "analizado", subj_3sg: "analice", ind_3sg: "analiza" },
    EsVerb { lemma: "añadir", gerund: "añadiendo", participle: "añadido", subj_3sg: "añada", ind_3sg: "añade" },
    EsVerb { lemma: "aplicar", gerund: "aplicando", participle: "aplicado", subj_3sg: "aplique", ind_3sg: "aplica" },
    EsVerb { lemma: "aprender", gerund: "aprendiendo", participle: "aprendido", subj_3sg: "aprenda", ind_3sg: "aprende" },
    EsVerb { lemma: "arreglar", gerund: "arreglando", participle: "arreglado", subj_3sg: "arregle", ind_3sg: "arregla" },
    EsVerb { lemma: "asegurar", gerund: "asegurando", participle: "asegurado", subj_3sg: "asegure", ind_3sg: "asegura" },
    EsVerb { lemma: "avanzar", gerund: "avanzando", participle: "avanzado", subj_3sg: "avance", ind_3sg: "avanza" },
    EsVerb { lemma: "ayudar", gerund: "ayudando", participle: "ayudado", subj_3sg: "ayude", ind_3sg: "ayuda" },
    EsVerb { lemma: "bajar", gerund: "bajando", participle: "bajado", subj_3sg: "baje", ind_3sg: "baja" },
    EsVerb { lemma: "bloquear", gerund: "bloqueando", participle: "bloqueado", subj_3sg: "bloquee", ind_3sg: "bloquea" },
    EsVerb { lemma: "borrar", gerund: "borrando", participle: "borrado", subj_3sg: "borre", ind_3sg: "borra" },
    EsVerb { lemma: "buscar", gerund: "buscando", participle: "buscado", subj_3sg: "busque", ind_3sg: "busca" },
    EsVerb { lemma: "caer", gerund: "cayendo", participle: "caído", subj_3sg: "caiga", ind_3sg: "cae" },
    EsVerb { lemma: "calcular", gerund: "calculando", participle: "calculado", subj_3sg: "calcule", ind_3sg: "calcula" },
    EsVerb { lemma: "cambiar", gerund: "cambiando", participle: "cambiado", subj_3sg: "cambie", ind_3sg: "cambia" },
    EsVerb { lemma: "cancelar", gerund: "cancelando", participle: "cancelado", subj_3sg: "cancele", ind_3sg: "cancela" },
    EsVerb { lemma: "cargar", gerund: "cargando", participle: "cargado", subj_3sg: "cargue", ind_3sg: "carga" },
    EsVerb { lemma: "cerrar", gerund: "cerrando", participle: "cerrado", subj_3sg: "cierre", ind_3sg: "cierra" },
    EsVerb { lemma: "comparar", gerund: "comparando", participle: "comparado", subj_3sg: "compare", ind_3sg: "compara" },
    EsVerb { lemma: "compilar", gerund: "compilando", participle: "compilado", subj_3sg: "compile", ind_3sg: "compila" },
    EsVerb { lemma: "completar", gerund: "completando", participle: "completado", subj_3sg: "complete", ind_3sg: "completa" },
    EsVerb { lemma: "comprobar", gerund: "comprobando", participle: "comprobado", subj_3sg: "compruebe", ind_3sg: "comprueba" },
    EsVerb { lemma: "conectar", gerund: "conectando", participle: "conectado", subj_3sg: "conecte", ind_3sg: "conecta" },
    EsVerb { lemma: "configurar", gerund: "configurando", participle: "configurado", subj_3sg: "configure", ind_3sg: "configura" },
    EsVerb { lemma: "confirmar", gerund: "confirmando", participle: "confirmado", subj_3sg: "confirme", ind_3sg: "confirma" },
    EsVerb { lemma: "construir", gerund: "construyendo", participle: "construido", subj_3sg: "construya", ind_3sg: "construye" },
    EsVerb { lemma: "continuar", gerund: "continuando", participle: "continuado", subj_3sg: "continúe", ind_3sg: "continúa" },
    EsVerb { lemma: "convertir", gerund: "convirtiendo", participle: "convertido", subj_3sg: "convierta", ind_3sg: "convierte" },
    EsVerb { lemma: "copiar", gerund: "copiando", participle: "copiado", subj_3sg: "copie", ind_3sg: "copia" },
    EsVerb { lemma: "corregir", gerund: "corrigiendo", participle: "corregido", subj_3sg: "corrija", ind_3sg: "corrige" },
    EsVerb { lemma: "correr", gerund: "corriendo", participle: "corrido", subj_3sg: "corra", ind_3sg: "corre" },
    EsVerb { lemma: "crear", gerund: "creando", participle: "creado", subj_3sg: "cree", ind_3sg: "crea" },
    EsVerb { lemma: "cubrir", gerund: "cubriendo", participle: "cubierto", subj_3sg: "cubra", ind_3sg: "cubre" },
    EsVerb { lemma: "dar", gerund: "dando", participle: "dado", subj_3sg: "dé", ind_3sg: "da" },
    EsVerb { lemma: "decir", gerund: "diciendo", participle: "dicho", subj_3sg: "diga", ind_3sg: "dice" },
    EsVerb { lemma: "dejar", gerund: "dejando", participle: "dejado", subj_3sg: "deje", ind_3sg: "deja" },
    EsVerb { lemma: "depurar", gerund: "depurando", participle: "depurado", subj_3sg: "depure", ind_3sg: "depura" },
    EsVerb { lemma: "desactivar", gerund: "desactivando", participle: "desactivado", subj_3sg: "desactive", ind_3sg: "desactiva" },
    EsVerb { lemma: "descargar", gerund: "descargando", participle: "descargado", subj_3sg: "descargue", ind_3sg: "descarga" },
    EsVerb { lemma: "desconectar", gerund: "desconectando", participle: "desconectado", subj_3sg: "desconecte", ind_3sg: "desconecta" },
    EsVerb { lemma: "describir", gerund: "describiendo", participle: "descrito", subj_3sg: "describa", ind_3sg: "describe" },
    EsVerb { lemma: "desplegar", gerund: "desplegando", participle: "desplegado", subj_3sg: "despliegue", ind_3sg: "despliega" },
    EsVerb { lemma: "detectar", gerund: "detectando", participle: "detectado", subj_3sg: "detecte", ind_3sg: "detecta" },
    EsVerb { lemma: "detener", gerund: "deteniendo", participle: "detenido", subj_3sg: "detenga", ind_3sg: "detiene" },
    EsVerb { lemma: "devolver", gerund: "devolviendo", participle: "devuelto", subj_3sg: "devuelva", ind_3sg: "devuelve" },
    EsVerb { lemma: "diseñar", gerund: "diseñando", participle: "diseñado", subj_3sg: "diseñe", ind_3sg: "diseña" },
    EsVerb { lemma: "editar", gerund: "editando", participle: "editado", subj_3sg: "edite", ind_3sg: "edita" },
    EsVerb { lemma: "ejecutar", gerund: "ejecutando", participle: "ejecutado", subj_3sg: "ejecute", ind_3sg: "ejecuta" },
    EsVerb { lemma: "eliminar", gerund: "eliminando", participle: "eliminado", subj_3sg: "elimine", ind_3sg: "elimina" },
    EsVerb { lemma: "empezar", gerund: "empezando", participle: "empezado", subj_3sg: "empiece", ind_3sg: "empieza" },
    EsVerb { lemma: "encontrar", gerund: "encontrando", participle: "encontrado", subj_3sg: "encuentre", ind_3sg: "encuentra" },
    EsVerb { lemma: "enviar", gerund: "enviando", participle: "enviado", subj_3sg: "envíe", ind_3sg: "envía" },
    EsVerb { lemma: "escribir", gerund: "escribiendo", participle: "escrito", subj_3sg: "escriba", ind_3sg: "escribe" },
    EsVerb { lemma: "escuchar", gerund: "escuchando", participle: "escuchado", subj_3sg: "escuche", ind_3sg: "escucha" },
    EsVerb { lemma: "esperar", gerund: "esperando", participle: "esperado", subj_3sg: "espere", ind_3sg: "espera" },
    EsVerb { lemma: "evaluar", gerund: "evaluando", participle: "evaluado", subj_3sg: "evalúe", ind_3sg: "evalúa" },
    EsVerb { lemma: "evitar", gerund: "evitando", participle: "evitado", subj_3sg: "evite", ind_3sg: "evita" },
    EsVerb { lemma: "explicar", gerund: "explicando", participle: "explicado", subj_3sg: "explique", ind_3sg: "explica" },
    EsVerb { lemma: "exportar", gerund: "exportando", participle: "exportado", subj_3sg: "exporte", ind_3sg: "exporta" },
    EsVerb { lemma: "fallar", gerund: "fallando", participle: "fallado", subj_3sg: "falle", ind_3sg: "falla" },
    EsVerb { lemma: "filtrar", gerund: "filtrando", participle: "filtrado", subj_3sg: "filtre", ind_3sg: "filtra" },
    EsVerb { lemma: "formatear", gerund: "formateando", participle: "formateado", subj_3sg: "formatee", ind_3sg: "formatea" },
    EsVerb { lemma: "funcionar", gerund: "funcionando", participle: "funcionado", subj_3sg: "funcione", ind_3sg: "funciona" },
    EsVerb { lemma: "generar", gerund: "generando", participle: "generado", subj_3sg: "genere", ind_3sg: "genera" },
    EsVerb { lemma: "guardar", gerund: "guardando", participle: "guardado", subj_3sg: "guarde", ind_3sg: "guarda" },
    EsVerb { lemma: "hacer", gerund: "haciendo", participle: "hecho", subj_3sg: "haga", ind_3sg: "hace" },
    EsVerb { lemma: "implementar", gerund: "implementando", participle: "implementado", subj_3sg: "implemente", ind_3sg: "implementa" },
    EsVerb { lemma: "importar", gerund: "importando", participle: "importado", subj_3sg: "importe", ind_3sg: "importa" },
    EsVerb { lemma: "imprimir", gerund: "imprimiendo", participle: "impreso", subj_3sg: "imprima", ind_3sg: "imprime" },
    EsVerb { lemma: "incluir", gerund: "incluyendo", participle: "incluido", subj_3sg: "incluya", ind_3sg: "incluye" },
    EsVerb { lemma: "iniciar", gerund: "iniciando", participle: "iniciado", subj_3sg: "inicie", ind_3sg: "inicia" },
    EsVerb { lemma: "instalar", gerund: "instalando", participle: "instalado", subj_3sg: "instale", ind_3sg: "instala" },
    EsVerb { lemma: "integrar", gerund: "integrando", participle: "integrado", subj_3sg: "integre", ind_3sg: "integra" },
    EsVerb { lemma: "intentar", gerund: "intentando", participle: "intentado", subj_3sg: "intente", ind_3sg: "intenta" },
    EsVerb { lemma: "ir", gerund: "yendo", participle: "ido", subj_3sg: "vaya", ind_3sg: "va" },
    EsVerb { lemma: "lanzar", gerund: "lanzando", participle: "lanzado", subj_3sg: "lance", ind_3sg: "lanza" },
    EsVerb { lemma: "leer", gerund: "leyendo", participle: "leído", subj_3sg: "lea", ind_3sg: "lee" },
    EsVerb { lemma: "limpiar", gerund: "limpiando", participle: "limpiado", subj_3sg: "limpie", ind_3sg: "limpia" },
    EsVerb { lemma: "llamar", gerund: "llamando", participle: "llamado", subj_3sg: "llame", ind_3sg: "llama" },
    EsVerb { lemma: "llegar", gerund: "llegando", participle: "llegado", subj_3sg: "llegue", ind_3sg: "llega" },
    EsVerb { lemma: "llevar", gerund: "llevando", participle: "llevado", subj_3sg: "lleve", ind_3sg: "lleva" },
    EsVerb { lemma: "manejar", gerund: "manejando", participle: "manejado", subj_3sg: "maneje", ind_3sg: "maneja" },
    EsVerb { lemma: "mantener", gerund: "manteniendo", participle: "mantenido", subj_3sg: "mantenga", ind_3sg: "mantiene" },
    EsVerb { lemma: "marcar", gerund: "marcando", participle: "marcado", subj_3sg: "marque", ind_3sg: "marca" },
    EsVerb { lemma: "mejorar", gerund: "mejorando", participle: "mejorado", subj_3sg: "mejore", ind_3sg: "mejora" },
    EsVerb { lemma: "migrar", gerund: "migrando", participle: "migrado", subj_3sg: "migre", ind_3sg: "migra" },
    EsVerb { lemma: "mostrar", gerund: "mostrando", participle: "mostrado", subj_3sg: "muestre", ind_3sg: "muestra" },
    EsVerb { lemma: "mover", gerund: "moviendo", participle: "movido", subj_3sg: "mueva", ind_3sg: "mueve" },
    EsVerb { lemma: "necesitar", gerund: "necesitando", participle: "necesitado", subj_3sg: "necesite", ind_3sg: "necesita" },
    EsVerb { lemma: "obtener", gerund: "obteniendo", participle: "obtenido", subj_3sg: "obtenga", ind_3sg: "obtiene" },
    EsVerb { lemma: "ocultar", gerund: "ocultando", participle: "ocultado", subj_3sg: "oculte", ind_3sg: "oculta" },
    EsVerb { lemma: "optimizar", gerund: "optimizando", participle: "optimizado", subj_3sg: "optimice", ind_3sg: "optimiza" },
    EsVerb { lemma: "ordenar", gerund: "ordenando", participle: "ordenado", subj_3sg: "ordene", ind_3sg: "ordena" },
    EsVerb { lemma: "parar", gerund: "parando", participle: "parado", subj_3sg: "pare", ind_3sg: "para" },
    EsVerb { lemma: "pasar", gerund: "pasando", participle: "pasado", subj_3sg: "pase", ind_3sg: "pasa" },
    EsVerb { lemma: "pedir", gerund: "pidiendo", participle: "pedido", subj_3sg: "pida", ind_3sg: "pide" },
    EsVerb { lemma: "pegar", gerund: "pegando", participle: "pegado", subj_3sg: "pegue", ind_3sg: "pega" },
    EsVerb { lemma: "perder", gerund: "perdiendo", participle: "perdido", subj_3sg: "pierda", ind_3sg: "pierde" },
    EsVerb { lemma: "poder", gerund: "pudiendo", participle: "podido", subj_3sg: "pueda", ind_3sg: "puede" },
    EsVerb { lemma: "poner", gerund: "poniendo", participle: "puesto", subj_3sg: "ponga", ind_3sg: "pone" },
    EsVerb { lemma: "probar", gerund: "probando", participle: "probado", subj_3sg: "pruebe", ind_3sg: "prueba" },
    EsVerb { lemma: "procesar", gerund: "procesando", participle: "procesado", subj_3sg: "procese", ind_3sg: "procesa" },
    EsVerb { lemma: "publicar", gerund: "publicando", participle: "publicado", subj_3sg: "publique", ind_3sg: "publica" },
    EsVerb { lemma: "quedar", gerund: "quedando", participle: "quedado", subj_3sg: "quede", ind_3sg: "queda" },
    EsVerb { lemma: "querer", gerund: "queriendo", participle: "querido", subj_3sg: "quiera", ind_3sg: "quiere" },
    EsVerb { lemma: "quitar", gerund: "quitando", participle: "quitado", subj_3sg: "quite", ind_3sg: "quita" },
    EsVerb { lemma: "recibir", gerund: "recibiendo", participle: "recibido", subj_3sg: "reciba", ind_3sg: "recibe" },
    EsVerb { lemma: "refactorizar", gerund: "refactorizando", participle: "refactorizado", subj_3sg: "refactorice", ind_3sg: "refactoriza" },
    EsVerb { lemma: "reiniciar", gerund: "reiniciando", participle: "reiniciado", subj_3sg: "reinicie", ind_3sg: "reinicia" },
    EsVerb { lemma: "renderizar", gerund: "renderizando", participle: "renderizado", subj_3sg: "renderice", ind_3sg: "renderiza" },
    EsVerb { lemma: "resolver", gerund: "resolviendo", participle: "resuelto", subj_3sg: "resuelva", ind_3sg: "resuelve" },
    EsVerb { lemma: "responder", gerund: "respondiendo", participle: "respondido", subj_3sg: "responda", ind_3sg: "responde" },
    EsVerb { lemma: "resumir", gerund: "resumiendo", participle: "resumido", subj_3sg: "resuma", ind_3sg: "resume" },
    EsVerb { lemma: "revisar", gerund: "revisando", participle: "revisado", subj_3sg: "revise", ind_3sg: "revisa" },
    EsVerb { lemma: "romper", gerund: "rompiendo", participle: "roto", subj_3sg: "rompa", ind_3sg: "rompe" },
    EsVerb { lemma: "saber", gerund: "sabiendo", participle: "sabido", subj_3sg: "sepa", ind_3sg: "sabe" },
    EsVerb { lemma: "salir", gerund: "saliendo", participle: "salido", subj_3sg: "salga", ind_3sg: "sale" },
    EsVerb { lemma: "seguir", gerund: "siguiendo", participle: "seguido", subj_3sg: "siga", ind_3sg: "sigue" },
    EsVerb { lemma: "ser", gerund: "siendo", participle: "sido", subj_3sg: "sea", ind_3sg: "es" },
    EsVerb { lemma: "sincronizar", gerund: "sincronizando", participle: "sincronizado", subj_3sg: "sincronice", ind_3sg: "sincroniza" },
    EsVerb { lemma: "subir", gerund: "subiendo", participle: "subido", subj_3sg: "suba", ind_3sg: "sube" },
    EsVerb { lemma: "tardar", gerund: "tardando", participle: "tardado", subj_3sg: "tarde", ind_3sg: "tarda" },
    EsVerb { lemma: "tener", gerund: "teniendo", participle: "tenido", subj_3sg: "tenga", ind_3sg: "tiene" },
    EsVerb { lemma: "terminar", gerund: "terminando", participle: "terminado", subj_3sg: "termine", ind_3sg: "termina" },
    EsVerb { lemma: "trabajar", gerund: "trabajando", participle: "trabajado", subj_3sg: "trabaje", ind_3sg: "trabaja" },
    EsVerb { lemma: "traducir", gerund: "traduciendo", participle: "traducido", subj_3sg: "traduzca", ind_3sg: "traduce" },
    EsVerb { lemma: "traer", gerund: "trayendo", participle: "traído", subj_3sg: "traiga", ind_3sg: "trae" },
    EsVerb { lemma: "usar", gerund: "usando", participle: "usado", subj_3sg: "use", ind_3sg: "usa" },
    EsVerb { lemma: "validar", gerund: "validando", participle: "validado", subj_3sg: "valide", ind_3sg: "valida" },
    EsVerb { lemma: "venir", gerund: "viniendo", participle: "venido", subj_3sg: "venga", ind_3sg: "viene" },
    EsVerb { lemma: "ver", gerund: "viendo", participle: "visto", subj_3sg: "vea", ind_3sg: "ve" },
    EsVerb { lemma: "verificar", gerund: "verificando", participle: "verificado", subj_3sg: "verifique", ind_3sg: "verifica" },
    EsVerb { lemma: "volver", gerund: "volviendo", participle: "vuelto", subj_3sg: "vuelva", ind_3sg: "vuelve" },
];

/// ~125 verbos ingleses núcleo (desarrollo + conversación diaria).
pub const EN_VERBS: &[EnVerb] = &[
    EnVerb { base: "add", ing: "adding", participle: "added", third_sg: "adds", past_only: None },
    EnVerb { base: "apply", ing: "applying", participle: "applied", third_sg: "applies", past_only: None },
    EnVerb { base: "audit", ing: "auditing", participle: "audited", third_sg: "audits", past_only: None },
    EnVerb { base: "avoid", ing: "avoiding", participle: "avoided", third_sg: "avoids", past_only: None },
    EnVerb { base: "be", ing: "being", participle: "been", third_sg: "is", past_only: Some("was") },
    EnVerb { base: "become", ing: "becoming", participle: "become", third_sg: "becomes", past_only: Some("became") },
    EnVerb { base: "begin", ing: "beginning", participle: "begun", third_sg: "begins", past_only: Some("began") },
    EnVerb { base: "benchmark", ing: "benchmarking", participle: "benchmarked", third_sg: "benchmarks", past_only: None },
    EnVerb { base: "block", ing: "blocking", participle: "blocked", third_sg: "blocks", past_only: None },
    EnVerb { base: "break", ing: "breaking", participle: "broken", third_sg: "breaks", past_only: Some("broke") },
    EnVerb { base: "bring", ing: "bringing", participle: "brought", third_sg: "brings", past_only: None },
    EnVerb { base: "build", ing: "building", participle: "built", third_sg: "builds", past_only: None },
    EnVerb { base: "call", ing: "calling", participle: "called", third_sg: "calls", past_only: None },
    EnVerb { base: "catch", ing: "catching", participle: "caught", third_sg: "catches", past_only: None },
    EnVerb { base: "change", ing: "changing", participle: "changed", third_sg: "changes", past_only: None },
    EnVerb { base: "check", ing: "checking", participle: "checked", third_sg: "checks", past_only: None },
    EnVerb { base: "choose", ing: "choosing", participle: "chosen", third_sg: "chooses", past_only: Some("chose") },
    EnVerb { base: "clean", ing: "cleaning", participle: "cleaned", third_sg: "cleans", past_only: None },
    EnVerb { base: "close", ing: "closing", participle: "closed", third_sg: "closes", past_only: None },
    EnVerb { base: "commit", ing: "committing", participle: "committed", third_sg: "commits", past_only: None },
    EnVerb { base: "compile", ing: "compiling", participle: "compiled", third_sg: "compiles", past_only: None },
    EnVerb { base: "connect", ing: "connecting", participle: "connected", third_sg: "connects", past_only: None },
    EnVerb { base: "continue", ing: "continuing", participle: "continued", third_sg: "continues", past_only: None },
    EnVerb { base: "copy", ing: "copying", participle: "copied", third_sg: "copies", past_only: None },
    EnVerb { base: "crash", ing: "crashing", participle: "crashed", third_sg: "crashes", past_only: None },
    EnVerb { base: "create", ing: "creating", participle: "created", third_sg: "creates", past_only: None },
    EnVerb { base: "cut", ing: "cutting", participle: "cut", third_sg: "cuts", past_only: None },
    EnVerb { base: "debug", ing: "debugging", participle: "debugged", third_sg: "debugs", past_only: None },
    EnVerb { base: "delete", ing: "deleting", participle: "deleted", third_sg: "deletes", past_only: None },
    EnVerb { base: "deploy", ing: "deploying", participle: "deployed", third_sg: "deploys", past_only: None },
    EnVerb { base: "disable", ing: "disabling", participle: "disabled", third_sg: "disables", past_only: None },
    EnVerb { base: "disconnect", ing: "disconnecting", participle: "disconnected", third_sg: "disconnects", past_only: None },
    EnVerb { base: "do", ing: "doing", participle: "done", third_sg: "does", past_only: Some("did") },
    EnVerb { base: "draw", ing: "drawing", participle: "drawn", third_sg: "draws", past_only: Some("drew") },
    EnVerb { base: "drive", ing: "driving", participle: "driven", third_sg: "drives", past_only: Some("drove") },
    EnVerb { base: "edit", ing: "editing", participle: "edited", third_sg: "edits", past_only: None },
    EnVerb { base: "enable", ing: "enabling", participle: "enabled", third_sg: "enables", past_only: None },
    EnVerb { base: "explain", ing: "explaining", participle: "explained", third_sg: "explains", past_only: None },
    EnVerb { base: "export", ing: "exporting", participle: "exported", third_sg: "exports", past_only: None },
    EnVerb { base: "fail", ing: "failing", participle: "failed", third_sg: "fails", past_only: None },
    EnVerb { base: "fall", ing: "falling", participle: "fallen", third_sg: "falls", past_only: Some("fell") },
    EnVerb { base: "fetch", ing: "fetching", participle: "fetched", third_sg: "fetches", past_only: None },
    EnVerb { base: "filter", ing: "filtering", participle: "filtered", third_sg: "filters", past_only: None },
    EnVerb { base: "find", ing: "finding", participle: "found", third_sg: "finds", past_only: None },
    EnVerb { base: "finish", ing: "finishing", participle: "finished", third_sg: "finishes", past_only: None },
    EnVerb { base: "fix", ing: "fixing", participle: "fixed", third_sg: "fixes", past_only: None },
    EnVerb { base: "forget", ing: "forgetting", participle: "forgotten", third_sg: "forgets", past_only: Some("forgot") },
    EnVerb { base: "format", ing: "formatting", participle: "formatted", third_sg: "formats", past_only: None },
    EnVerb { base: "freeze", ing: "freezing", participle: "frozen", third_sg: "freezes", past_only: Some("froze") },
    EnVerb { base: "get", ing: "getting", participle: "got", third_sg: "gets", past_only: None },
    EnVerb { base: "give", ing: "giving", participle: "given", third_sg: "gives", past_only: Some("gave") },
    EnVerb { base: "go", ing: "going", participle: "gone", third_sg: "goes", past_only: Some("went") },
    EnVerb { base: "grow", ing: "growing", participle: "grown", third_sg: "grows", past_only: Some("grew") },
    EnVerb { base: "handle", ing: "handling", participle: "handled", third_sg: "handles", past_only: None },
    EnVerb { base: "hang", ing: "hanging", participle: "hung", third_sg: "hangs", past_only: None },
    EnVerb { base: "have", ing: "having", participle: "had", third_sg: "has", past_only: None },
    EnVerb { base: "help", ing: "helping", participle: "helped", third_sg: "helps", past_only: None },
    EnVerb { base: "hit", ing: "hitting", participle: "hit", third_sg: "hits", past_only: None },
    EnVerb { base: "hold", ing: "holding", participle: "held", third_sg: "holds", past_only: None },
    EnVerb { base: "implement", ing: "implementing", participle: "implemented", third_sg: "implements", past_only: None },
    EnVerb { base: "import", ing: "importing", participle: "imported", third_sg: "imports", past_only: None },
    EnVerb { base: "improve", ing: "improving", participle: "improved", third_sg: "improves", past_only: None },
    EnVerb { base: "install", ing: "installing", participle: "installed", third_sg: "installs", past_only: None },
    EnVerb { base: "keep", ing: "keeping", participle: "kept", third_sg: "keeps", past_only: None },
    EnVerb { base: "know", ing: "knowing", participle: "known", third_sg: "knows", past_only: Some("knew") },
    EnVerb { base: "leak", ing: "leaking", participle: "leaked", third_sg: "leaks", past_only: None },
    EnVerb { base: "leave", ing: "leaving", participle: "left", third_sg: "leaves", past_only: None },
    EnVerb { base: "lint", ing: "linting", participle: "linted", third_sg: "lints", past_only: None },
    EnVerb { base: "list", ing: "listing", participle: "listed", third_sg: "lists", past_only: None },
    EnVerb { base: "load", ing: "loading", participle: "loaded", third_sg: "loads", past_only: None },
    EnVerb { base: "lock", ing: "locking", participle: "locked", third_sg: "locks", past_only: None },
    EnVerb { base: "log", ing: "logging", participle: "logged", third_sg: "logs", past_only: None },
    EnVerb { base: "look", ing: "looking", participle: "looked", third_sg: "looks", past_only: None },
    EnVerb { base: "lose", ing: "losing", participle: "lost", third_sg: "loses", past_only: None },
    EnVerb { base: "make", ing: "making", participle: "made", third_sg: "makes", past_only: None },
    EnVerb { base: "match", ing: "matching", participle: "matched", third_sg: "matches", past_only: None },
    EnVerb { base: "mean", ing: "meaning", participle: "meant", third_sg: "means", past_only: None },
    EnVerb { base: "merge", ing: "merging", participle: "merged", third_sg: "merges", past_only: None },
    EnVerb { base: "move", ing: "moving", participle: "moved", third_sg: "moves", past_only: None },
    EnVerb { base: "need", ing: "needing", participle: "needed", third_sg: "needs", past_only: None },
    EnVerb { base: "open", ing: "opening", participle: "opened", third_sg: "opens", past_only: None },
    EnVerb { base: "optimize", ing: "optimizing", participle: "optimized", third_sg: "optimizes", past_only: None },
    EnVerb { base: "parse", ing: "parsing", participle: "parsed", third_sg: "parses", past_only: None },
    EnVerb { base: "pass", ing: "passing", participle: "passed", third_sg: "passes", past_only: None },
    EnVerb { base: "patch", ing: "patching", participle: "patched", third_sg: "patches", past_only: None },
    EnVerb { base: "pay", ing: "paying", participle: "paid", third_sg: "pays", past_only: None },
    EnVerb { base: "print", ing: "printing", participle: "printed", third_sg: "prints", past_only: None },
    EnVerb { base: "profile", ing: "profiling", participle: "profiled", third_sg: "profiles", past_only: None },
    EnVerb { base: "publish", ing: "publishing", participle: "published", third_sg: "publishes", past_only: None },
    EnVerb { base: "pull", ing: "pulling", participle: "pulled", third_sg: "pulls", past_only: None },
    EnVerb { base: "push", ing: "pushing", participle: "pushed", third_sg: "pushes", past_only: None },
    EnVerb { base: "put", ing: "putting", participle: "put", third_sg: "puts", past_only: None },
    EnVerb { base: "read", ing: "reading", participle: "read", third_sg: "reads", past_only: None },
    EnVerb { base: "refactor", ing: "refactoring", participle: "refactored", third_sg: "refactors", past_only: None },
    EnVerb { base: "remove", ing: "removing", participle: "removed", third_sg: "removes", past_only: None },
    EnVerb { base: "render", ing: "rendering", participle: "rendered", third_sg: "renders", past_only: None },
    EnVerb { base: "reset", ing: "resetting", participle: "reset", third_sg: "resets", past_only: None },
    EnVerb { base: "restart", ing: "restarting", participle: "restarted", third_sg: "restarts", past_only: None },
    EnVerb { base: "retry", ing: "retrying", participle: "retried", third_sg: "retries", past_only: None },
    EnVerb { base: "return", ing: "returning", participle: "returned", third_sg: "returns", past_only: None },
    EnVerb { base: "revert", ing: "reverting", participle: "reverted", third_sg: "reverts", past_only: None },
    EnVerb { base: "review", ing: "reviewing", participle: "reviewed", third_sg: "reviews", past_only: None },
    EnVerb { base: "run", ing: "running", participle: "run", third_sg: "runs", past_only: Some("ran") },
    EnVerb { base: "save", ing: "saving", participle: "saved", third_sg: "saves", past_only: None },
    EnVerb { base: "say", ing: "saying", participle: "said", third_sg: "says", past_only: None },
    EnVerb { base: "search", ing: "searching", participle: "searched", third_sg: "searches", past_only: None },
    EnVerb { base: "see", ing: "seeing", participle: "seen", third_sg: "sees", past_only: Some("saw") },
    EnVerb { base: "seem", ing: "seeming", participle: "seemed", third_sg: "seems", past_only: None },
    EnVerb { base: "sell", ing: "selling", participle: "sold", third_sg: "sells", past_only: None },
    EnVerb { base: "send", ing: "sending", participle: "sent", third_sg: "sends", past_only: None },
    EnVerb { base: "set", ing: "setting", participle: "set", third_sg: "sets", past_only: None },
    EnVerb { base: "show", ing: "showing", participle: "shown", third_sg: "shows", past_only: Some("showed") },
    EnVerb { base: "skip", ing: "skipping", participle: "skipped", third_sg: "skips", past_only: None },
    EnVerb { base: "sort", ing: "sorting", participle: "sorted", third_sg: "sorts", past_only: None },
    EnVerb { base: "speak", ing: "speaking", participle: "spoken", third_sg: "speaks", past_only: Some("spoke") },
    EnVerb { base: "spend", ing: "spending", participle: "spent", third_sg: "spends", past_only: None },
    EnVerb { base: "stand", ing: "standing", participle: "stood", third_sg: "stands", past_only: None },
    EnVerb { base: "start", ing: "starting", participle: "started", third_sg: "starts", past_only: None },
    EnVerb { base: "stop", ing: "stopping", participle: "stopped", third_sg: "stops", past_only: None },
    EnVerb { base: "summarize", ing: "summarizing", participle: "summarized", third_sg: "summarizes", past_only: None },
    EnVerb { base: "support", ing: "supporting", participle: "supported", third_sg: "supports", past_only: None },
    EnVerb { base: "sync", ing: "syncing", participle: "synced", third_sg: "syncs", past_only: None },
    EnVerb { base: "take", ing: "taking", participle: "taken", third_sg: "takes", past_only: Some("took") },
    EnVerb { base: "tell", ing: "telling", participle: "told", third_sg: "tells", past_only: None },
    EnVerb { base: "test", ing: "testing", participle: "tested", third_sg: "tests", past_only: None },
    EnVerb { base: "throw", ing: "throwing", participle: "thrown", third_sg: "throws", past_only: Some("threw") },
    EnVerb { base: "trace", ing: "tracing", participle: "traced", third_sg: "traces", past_only: None },
    EnVerb { base: "type", ing: "typing", participle: "typed", third_sg: "types", past_only: None },
    EnVerb { base: "understand", ing: "understanding", participle: "understood", third_sg: "understands", past_only: None },
    EnVerb { base: "unlock", ing: "unlocking", participle: "unlocked", third_sg: "unlocks", past_only: None },
    EnVerb { base: "update", ing: "updating", participle: "updated", third_sg: "updates", past_only: None },
    EnVerb { base: "upgrade", ing: "upgrading", participle: "upgraded", third_sg: "upgrades", past_only: None },
    EnVerb { base: "upload", ing: "uploading", participle: "uploaded", third_sg: "uploads", past_only: None },
    EnVerb { base: "use", ing: "using", participle: "used", third_sg: "uses", past_only: None },
    EnVerb { base: "validate", ing: "validating", participle: "validated", third_sg: "validates", past_only: None },
    EnVerb { base: "verify", ing: "verifying", participle: "verified", third_sg: "verifies", past_only: None },
    EnVerb { base: "want", ing: "wanting", participle: "wanted", third_sg: "wants", past_only: None },
    EnVerb { base: "win", ing: "winning", participle: "won", third_sg: "wins", past_only: None },
    EnVerb { base: "work", ing: "working", participle: "worked", third_sg: "works", past_only: None },
    EnVerb { base: "write", ing: "writing", participle: "written", third_sg: "writes", past_only: Some("wrote") },
];

/// Sustantivos/adverbios españoles que terminan en `-ando`/`-iendo` pero NO son gerundios.
pub fn is_es_gerund_false_positive(folded: &str) -> bool {
    matches!(
        folded,
        "cuando"
            | "comando"
            | "comandos"
            | "mando"
            | "bando"
            | "blando"
            | "aguinaldo"
            | "memorando"
            | "contrabando"
            | "dividendo"
            | "fernando"
            | "armando"
            | "rolando"
            | "edmundo"
            | "segundo"
            | "profundo"
            | "mundo"
            | "fondo"
            | "redondo"
    )
}

/// Pliega un carácter español preservando `ñ` (para matching de prefijos en `suffix_for_folded_partial`).
#[inline]
fn fold_es_char(c: char) -> char {
    match c {
        'Á' | 'À' | 'Ä' | 'á' | 'à' | 'ä' => 'a',
        'É' | 'È' | 'Ë' | 'é' | 'è' | 'ë' => 'e',
        'Í' | 'Ì' | 'Ï' | 'í' | 'ì' | 'ï' => 'i',
        'Ó' | 'Ò' | 'Ö' | 'ó' | 'ò' | 'ö' => 'o',
        'Ú' | 'Ù' | 'Ü' | 'ú' | 'ù' | 'ü' => 'u',
        'Ñ' => 'ñ',
        other => other.to_ascii_lowercase(),
    }
}

/// Pliega un carácter español colapsando también `ñ -> n` (consistente con `fold_spanish`).
#[inline]
fn fold_es_char_ascii(c: char) -> char {
    match fold_es_char(c) {
        'ñ' => 'n',
        other => other,
    }
}

#[inline]
fn eq_folded(a: &str, folded_b: &str) -> bool {
    a.chars().map(fold_es_char_ascii).eq(folded_b.chars().map(fold_es_char_ascii))
}

/// Reconoce si una palabra española es un gerundio válido (`-ando`, `-iendo`, `-yendo`).
pub fn is_es_gerund(raw: &str) -> bool {
    let folded = fold_spanish(&raw.to_lowercase());
    if folded.len() < 5 || is_es_gerund_false_positive(&folded) {
        return false;
    }
    folded == "yendo"
        || folded.ends_with("ando")
        || folded.ends_with("iendo")
        || folded.ends_with("yendo")
        || ES_VERBS.iter().any(|v| eq_folded(v.gerund, &folded))
}

/// Sustantivos frecuentes terminados en `-ado`/`-ido` que NO deben clasificarse como verbos
/// puros cuando van tras determinante (`el estado`, `un resultado`, `el contenido`).
pub fn is_es_participle_noun(folded: &str) -> bool {
    matches!(
        folded,
        "estado"
            | "estados"
            | "lado"
            | "lados"
            | "modo"
            | "modos"
            | "resultado"
            | "resultados"
            | "contenido"
            | "contenidos"
            | "sentido"
            | "sentidos"
            | "pedido"
            | "pedidos"
            | "partido"
            | "partidos"
            | "teclado"
            | "teclados"
            | "apartado"
            | "apartados"
            | "mercado"
            | "mercados"
            | "certificado"
            | "certificados"
            | "espaciado"
            | "autocompletado"
            | "listado"
            | "listados"
            | "encabezado"
            | "encabezados"
            | "sonido"
            | "sonidos"
            | "metodo"
            | "metodos"
            | "periodo"
            | "periodos"
            | "todo"
            | "todos"
            | "nada"
            | "cada"
            | "vida"
            | "salida"
            | "salidas"
            | "entrada"
            | "entradas"
            | "llamada"
            | "llamadas"
            | "medida"
            | "medidas"
            | "duplicado"
            | "duplicados"
            | "codigo"
    )
}

/// Participios irregulares españoles (masculino singular).
pub fn is_es_irregular_participle(folded: &str) -> bool {
    matches!(
        folded,
        "hecho"
            | "hecha"
            | "hechos"
            | "hechas"
            | "roto"
            | "rota"
            | "rotos"
            | "rotas"
            | "visto"
            | "vista"
            | "vistos"
            | "vistas"
            | "puesto"
            | "puesta"
            | "puestos"
            | "puestas"
            | "escrito"
            | "escrita"
            | "escritos"
            | "escritas"
            | "resuelto"
            | "resuelta"
            | "resueltos"
            | "resueltas"
            | "abierto"
            | "abierta"
            | "abiertos"
            | "abiertas"
            | "cubierto"
            | "cubierta"
            | "cubiertos"
            | "cubiertas"
            | "vuelto"
            | "vuelta"
            | "vueltos"
            | "vueltas"
            | "devuelto"
            | "devuelta"
            | "devueltos"
            | "devueltas"
            | "dicho"
            | "dicha"
            | "dichos"
            | "dichas"
            | "muerto"
            | "muerta"
            | "muertos"
            | "muertas"
            | "impreso"
            | "impresa"
            | "impresos"
            | "impresas"
            | "descrito"
            | "descrita"
            | "descritos"
            | "descritas"
            | "provisto"
            | "provista"
            | "satisfecho"
            | "satisfecha"
            | "sido"
            | "ido"
    )
}

/// Reconoce si una palabra española puede actuar como participio en tiempo compuesto o adjetival.
pub fn is_es_participle(raw: &str) -> bool {
    let folded = fold_spanish(&raw.to_lowercase());
    if is_es_irregular_participle(&folded) {
        return true;
    }
    if ES_VERBS.iter().any(|v| eq_folded(v.participle, &folded)) {
        return true;
    }
    if folded.len() < 5 {
        return false;
    }
    !matches!(
        folded.as_str(),
        "todo" | "todos" | "toda" | "todas" | "nada" | "cada" | "vida" | "metodo" | "periodo"
            | "codigo" | "modo" | "modos" | "lado" | "lados"
    ) && (folded.ends_with("ado")
        || folded.ends_with("ada")
        || folded.ends_with("ados")
        || folded.ends_with("adas")
        || folded.ends_with("ido")
        || folded.ends_with("ida")
        || folded.ends_with("idos")
        || folded.ends_with("idas"))
}

/// Reconoce formas de indicativo/imperativo presente frecuentes en ES que son agramaticales
/// justo tras `está`/`sigue`/`estaba`/`ha`/`han`/`he`.
pub fn is_es_indicative_or_imperative(folded: &str) -> bool {
    if matches!(
        folded,
        "para" | "esta" | "esta_" | "puede" | "debe" | "sigue" | "viene" | "lleva" | "anda"
            | "queda" | "nada" | "cada" | "vida" | "data" | "meta" | "nota" | "ruta" | "cuota"
            | "lista" | "linea" | "tabla" | "rama" | "fase" | "base" | "parte" | "clase"
            | "fuente" | "clave" | "tarea" | "regla" | "prueba" | "cola" | "vista" | "salida"
            | "entrada" | "llamada" | "ayuda" | "descarga" | "busqueda" | "limpieza"
    ) {
        return false;
    }
    ES_VERBS.iter().any(|v| eq_folded(v.ind_3sg, folded))
}

/// Reconoce si una palabra inglesa es forma `-ing` válida (incluyendo cortas como `using`, `doing`, `going`, `being`).
pub fn is_en_gerund(w: &str) -> bool {
    let low = w.to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "thing" | "things" | "string" | "strings" | "ring" | "king" | "wing" | "spring"
            | "bring" | "during" | "nothing" | "something" | "anything" | "everything"
            | "morning" | "evening" | "ceiling" | "setting" | "settings" | "warning"
            | "warnings" | "padding" | "spacing" | "binding" | "routing" | "staging"
    ) {
        return false;
    }
    if matches!(low.as_str(), "using" | "doing" | "going" | "being" | "dying" | "lying" | "tying") {
        return true;
    }
    if EN_VERBS.iter().any(|v| v.ing == low) {
        return true;
    }
    low.len() >= 6 && low.ends_with("ing") && low.is_ascii()
}

/// Participios pasivos/perfectivos irregulares EN.
pub fn is_en_irregular_participle(w: &str) -> bool {
    matches!(
        w,
        "broken"
            | "written"
            | "built"
            | "run"
            | "sent"
            | "done"
            | "made"
            | "found"
            | "taken"
            | "given"
            | "seen"
            | "gone"
            | "known"
            | "shown"
            | "kept"
            | "left"
            | "put"
            | "set"
            | "read"
            | "cut"
            | "hit"
            | "drawn"
            | "thrown"
            | "grown"
            | "chosen"
            | "frozen"
            | "driven"
            | "spoken"
            | "fallen"
            | "forgotten"
            | "begun"
            | "become"
            | "brought"
            | "caught"
            | "held"
            | "lost"
            | "paid"
            | "said"
            | "sold"
            | "spent"
            | "stood"
            | "told"
            | "understood"
            | "won"
            | "been"
            | "got"
            | "gotten"
            | "heard"
            | "hung"
            | "meant"
            | "met"
            | "thought"
            | "taught"
            | "worn"
            | "torn"
            | "hidden"
            | "bit"
            | "bitten"
    )
}

/// Reconoce si una palabra inglesa es un participio (`-ed` o irregular).
pub fn is_en_participle(w: &str) -> bool {
    let low = w.to_ascii_lowercase();
    if is_en_irregular_participle(&low) {
        return true;
    }
    if EN_VERBS.iter().any(|v| v.participle == low) {
        return true;
    }
    low.len() >= 5
        && low.ends_with("ed")
        && low.is_ascii()
        && !matches!(low.as_str(), "need" | "feed" | "seed" | "speed" | "shed" | "bed" | "red")
}

/// Palabras inglesas ambiguas (adjetivo/sustantivo) que SÍ son válidas tras `is`/`are`/`was`/`were`/`been`.
pub fn is_en_valid_after_be(w: &str) -> bool {
    matches!(
        w,
        "open" | "clean" | "fast" | "clear" | "ready" | "fine" | "free" | "empty" | "null"
            | "true" | "false" | "ok" | "good" | "bad" | "valid" | "invalid" | "live"
            | "alive" | "dead" | "done" | "slow" | "safe" | "new" | "old" | "full" | "real"
            | "short" | "long" | "small" | "large" | "big" | "simple" | "local" | "global"
            | "online" | "offline" | "active" | "idle" | "busy" | "wrong" | "right" | "sure"
            | "hard" | "easy" | "low" | "high" | "same" | "exact" | "missing" | "pending"
            | "available" | "compatible" | "stable" | "broken" | "fixed" | "built" | "enabled"
            | "disabled" | "complete" | "incomplete" | "correct" | "incorrect" | "visible"
            | "hidden" | "stuck" | "cool" | "nice" | "great" | "better" | "worse" | "not"
            | "still" | "already" | "always" | "never" | "now" | "here" | "there" | "very"
            | "too" | "only" | "just" | "also" | "even" | "actually" | "currently" | "a" | "an"
            | "the" | "this" | "that" | "my" | "your" | "our" | "its" | "in" | "on" | "at"
            | "for" | "from" | "to" | "by" | "with" | "no"
    )
}

/// Verbos base ingleses que tienen participio distinto (p. ej. `has break`, `have write`, `had go`).
pub fn en_base_differs_from_participle(w: &str) -> bool {
    EN_VERBS
        .iter()
        .any(|v| v.base == w && v.base != v.participle)
}

/// Verbos 3ª persona singular EN conocidos.
pub fn is_en_third_person_s(w: &str) -> bool {
    if matches!(w, "has" | "does" | "goes" | "is" | "was" | "seems" | "looks" | "means") {
        return true;
    }
    EN_VERBS.iter().any(|v| v.third_sg == w)
}

/// Verbos base puros e inambiguos EN para penalizar tras `it`/`he`/`she` (`it compile`, `it fail`).
pub fn is_en_unambiguous_base_verb(w: &str) -> bool {
    matches!(
        w,
        "compile"
            | "fail"
            | "work"
            | "write"
            | "break"
            | "build"
            | "run"
            | "return"
            | "show"
            | "crash"
            | "load"
            | "save"
            | "parse"
            | "render"
            | "start"
            | "stop"
            | "create"
            | "update"
            | "delete"
            | "check"
            | "pass"
            | "throw"
            | "use"
            | "need"
            | "want"
            | "take"
            | "make"
            | "give"
            | "get"
            | "keep"
            | "send"
            | "read"
            | "find"
            | "fix"
            | "look"
            | "seem"
            | "mean"
            | "go"
            | "do"
            | "have"
            | "appear"
            | "happen"
            | "become"
            | "require"
            | "support"
            | "contain"
            | "depend"
    )
}

/// Mapea cualquier forma flexionada conocida de un verbo ES o EN a su lema canónico.
/// Excluye preposiciones y palabras funcionales ambiguas (`de` vs `dé`, `para`, `a`, `va`, etc.).
pub fn lemmatize_verb(word: &str) -> Option<&'static str> {
    let low = word.trim().to_lowercase();
    if low.is_empty()
        || matches!(
            low.as_str(),
            "de" | "para" | "a" | "en" | "con" | "sin" | "por" | "el" | "la" | "lo" | "se"
                | "no" | "si" | "sí" | "te" | "me" | "le" | "ha" | "he" | "has" | "va" | "es"
                | "be" | "do" | "go" | "have" | "is" | "was" | "are" | "were"
        )
    {
        return None;
    }
    let folded = fold_spanish(&low);

    for v in ES_VERBS {
        let subj_match = if v.subj_3sg == "dé" {
            low == "dé"
        } else {
            eq_folded(v.subj_3sg, &folded)
        };
        if eq_folded(v.lemma, &folded)
            || eq_folded(v.gerund, &folded)
            || eq_folded(v.participle, &folded)
            || subj_match
            || eq_folded(v.ind_3sg, &folded)
        {
            return Some(v.lemma);
        }
    }

    if low.is_ascii() {
        for v in EN_VERBS {
            if low == v.base
                || low == v.ing
                || low == v.participle
                || low == v.third_sg
                || v.past_only == Some(low.as_str())
            {
                return Some(v.base);
            }
        }
    }
    None
}

/// Devuelve las formas flexionadas conocidas de un lema (máx. 6) para backoff O(k) en Markov.
pub fn verb_forms_for_lemma(lemma: &str) -> Vec<&'static str> {
    let low = lemma.trim().to_lowercase();
    let folded = fold_spanish(&low);
    for v in ES_VERBS {
        if eq_folded(v.lemma, &folded) {
            let mut forms = vec![v.lemma, v.gerund, v.participle, v.subj_3sg, v.ind_3sg];
            forms.dedup();
            return forms;
        }
    }
    if low.is_ascii() {
        for v in EN_VERBS {
            if v.base == low {
                let mut forms = vec![v.base, v.ing, v.participle, v.third_sg];
                if let Some(p) = v.past_only {
                    forms.push(p);
                }
                forms.dedup();
                return forms;
            }
        }
    }
    Vec::new()
}

/// Indica si `folded_word` es el infinitivo de un verbo español conocido en la tabla.
#[inline]
pub fn is_es_known_infinitive(folded_word: &str) -> bool {
    ES_VERBS.iter().any(|v| eq_folded(v.lemma, folded_word))
}

fn is_es_has_prev2(p2_fold: &str) -> bool {
    matches!(
        p2_fold,
        "ya" | "tu" | "no" | "que" | "me" | "te" | "lo" | "la" | "le" | "nos" | "se"
            | "nunca" | "siempre"
    )
}

fn is_en_has_prev2(p2_low: &str) -> bool {
    matches!(
        p2_low,
        "it" | "he" | "she" | "this" | "that" | "which" | "who" | "there" | "already" | "just"
            | "still" | "never"
    )
}

/// Determina la forma verbal esperada según `(prev2, prev1)` e idioma preferido.
fn detect_expected_form(
    prev2: Option<&str>,
    prev1: &str,
    prefer_spanish: bool,
) -> Option<TargetForm> {
    let has_es_open_punct = crate::predictive::spanish_grammar::has_spanish_open_punct(prev1)
        || prev2.is_some_and(crate::predictive::spanish_grammar::has_spanish_open_punct);
    let p1_clean = crate::predictive::spanish_grammar::strip_opening_punct(prev1.trim());
    let p1_low = p1_clean.to_lowercase();
    let p1_fold = fold_spanish(&p1_low);
    let p2_low = prev2
        .map(|s| crate::predictive::spanish_grammar::strip_opening_punct(s.trim()).to_lowercase())
        .unwrap_or_default();
    let p2_fold = fold_spanish(&p2_low);

    if p1_low.is_empty() {
        return None;
    }

    // --- Español (preservar tilde exacta en `está`/`están`/`estás`/`esté`, más `esta` en contexto verbal) ---
    if (p1_low == "esta" && crate::predictive::spanish_grammar::is_esta_verb_context(prev2))
        || matches!(
        p1_low.as_str(),
        "está"
            | "están"
            | "estás"
            | "esté"
            | "estén"
            | "estés"
            | "estoy"
            | "estamos"
            | "estaba"
            | "estaban"
            | "estabas"
            | "estábamos"
            | "estuve"
            | "estuvo"
            | "estuvimos"
            | "estuvieron"
            | "estaré"
            | "estará"
            | "estarán"
            | "estaría"
            | "estarían"
            | "sigo"
            | "sigue"
            | "siguen"
            | "sigues"
            | "seguimos"
            | "seguía"
            | "seguia"
            | "anda"
            | "andan"
            | "llevo"
            | "lleva"
            | "llevamos"
            | "llevan"
            | "viene"
            | "vienen"
            | "continúa"
            | "continúan"
    ) {
        return Some(TargetForm::EsGerund);
    }

    if matches!(
        p1_low.as_str(),
        "ha" | "han"
            | "hemos"
            | "había"
            | "habia"
            | "habías"
            | "habíamos"
            | "habían"
            | "habian"
            | "habré"
            | "habrás"
            | "habrá"
            | "habra"
            | "habremos"
            | "habrán"
            | "habran"
            | "habría"
            | "habria"
            | "habrías"
            | "habríamos"
            | "habrían"
            | "habrian"
            | "haya"
            | "hayas"
            | "hayamos"
            | "hayan"
            | "hubiera"
            | "hubieras"
            | "hubiéramos"
            | "hubieran"
            | "hubiese"
            | "hubiesen"
            | "sido"
    ) {
        return Some(TargetForm::EsParticiple);
    }
    if p1_low == "he" {
        let prev2_is_en_modal_or_do = matches!(
            p2_low.as_str(),
            "can"
                | "could"
                | "should"
                | "would"
                | "will"
                | "must"
                | "does"
                | "did"
                | "doesn't"
                | "doesnt"
                | "didn't"
                | "didnt"
        );
        if prev2_is_en_modal_or_do {
            return None;
        }
        let es_p2 = has_es_open_punct
            || matches!(
                p2_fold.as_str(),
                "ya" | "yo" | "no" | "que" | "te" | "lo" | "la" | "le" | "nos" | "se"
                    | "nunca" | "siempre"
            );
        let en_p2 = matches!(
            p2_low.as_str(),
            "if" | "when" | "what" | "that" | "and" | "but" | "so" | "because" | "while"
                | "where" | "then" | "now" | "maybe" | "think" | "said" | "told" | "knows"
        );
        return Some(if en_p2 || (!es_p2 && !prefer_spanish) {
            TargetForm::EnThirdSg
        } else {
            TargetForm::EsParticiple
        });
    }
    if p1_low == "has" {
        let es_p2 = has_es_open_punct || is_es_has_prev2(p2_fold.as_str());
        let en_p2 = is_en_has_prev2(p2_low.as_str());
        return Some(if en_p2 || (!es_p2 && !prefer_spanish) {
            TargetForm::EnParticiple
        } else {
            TargetForm::EsParticiple
        });
    }

    if p1_fold == "que"
        && matches!(
            p2_fold.as_str(),
            "para" | "quiero" | "necesito" | "espero" | "sin" | "dudo" | "ojala" | "evitar" | "de"
        )
    {
        return Some(TargetForm::EsSubj);
    }

    if matches!(
        p1_fold.as_str(),
        "para"
            | "sin"
            | "al"
            | "puedes"
            | "puede"
            | "puedo"
            | "podemos"
            | "quiero"
            | "quiere"
            | "necesito"
            | "necesita"
            | "debe"
            | "debes"
            | "debo"
            | "intenta"
            | "intentar"
            | "evitar"
            | "lograr"
    ) || (p1_fold == "a"
        && matches!(
            p2_fold.as_str(),
            "voy" | "vas" | "va" | "vamos" | "vuelve" | "volver" | "empieza" | "ayuda"
        ))
        || (p1_fold == "que"
            && matches!(
                p2_fold.as_str(),
                "hay" | "tengo" | "tienes" | "tiene" | "tenemos"
            ))
        || (p1_fold == "de"
            && matches!(
                p2_fold.as_str(),
                "antes" | "despues" | "trata" | "deja" | "acaba" | "termina"
            ))
    {
        return Some(TargetForm::EsInf);
    }

    // --- Inglés ---
    if matches!(
        p1_low.as_str(),
        "is" | "are" | "am" | "was" | "were" | "been" | "it's" | "we're" | "they're" | "you're"
            | "i'm" | "that's" | "he's" | "she's" | "isn't" | "aren't" | "wasn't" | "weren't"
            | "still" | "currently" | "without" | "before" | "after" | "keep" | "avoid" | "stop"
            | "finish"
    ) {
        return Some(TargetForm::EnIng);
    }

    if matches!(p1_low.as_str(), "has" | "have" | "had" | "got" | "gets") {
        return Some(TargetForm::EnParticiple);
    }

    if matches!(
        p1_low.as_str(),
        "can"
            | "could"
            | "should"
            | "would"
            | "will"
            | "must"
            | "don't"
            | "dont"
            | "doesn't"
            | "doesnt"
            | "didn't"
            | "didnt"
            | "let's"
            | "lets"
    ) {
        return Some(TargetForm::EnBase);
    }

    if p1_low == "to" {
        let en_to_ctx = matches!(
            p2_low.as_str(),
            "have" | "has" | "had" | "want" | "wants" | "need" | "needs" | "try" | "trying"
                | "able" | "going" | "used" | "how" | "fail" | "fails" | "failed" | "way"
                | "time" | "ready" | "hard" | "easy"
        );
        if !prefer_spanish || en_to_ctx {
            return Some(TargetForm::EnBase);
        }
    }

    // Solo pronombres 3ª sg (`it`/`he`/`she`), NO `this`/`that` para nunca corromper sustantivos (`this test`, `this file`).
    if matches!(p1_low.as_str(), "it" | "he" | "she")
        && !matches!(
            p2_low.as_str(),
            "can"
                | "could"
                | "should"
                | "would"
                | "will"
                | "must"
                | "does"
                | "did"
                | "doesn't"
                | "doesnt"
                | "didn't"
                | "didnt"
        )
    {
        return Some(TargetForm::EnThirdSg);
    }

    None
}

/// Extrae el sufijo faltante de `target` respecto a `partial_chars`/`folded_partial` sin heap alloc por verbo.
#[inline]
fn suffix_for_folded_partial(
    target: &str,
    folded_partial: &str,
    partial_chars: usize,
) -> Option<String> {
    if partial_chars < 2 {
        return None;
    }
    let mut t_chars = target.chars();
    for p_ch in folded_partial.chars() {
        let t_ch = t_chars.next()?;
        if fold_es_char(t_ch) != p_ch {
            return None;
        }
    }
    let rest = t_chars.as_str();
    (!rest.is_empty()).then(|| rest.to_string())
}

/// Inflexión activa de un verbo parcial según contexto `(prev2, prev1)`.
///
/// Devuelve únicamente el sufijo faltante (p. ej. `("está", "corr")` -> `Some("iendo")`).
/// Totalmente seguro para UTF-8 (tildes y `ñ`).
pub fn inflect_partial_verb(
    prev2: Option<&str>,
    prev1: &str,
    partial: &str,
    prefer_spanish: bool,
) -> Option<String> {
    let partial_trimmed = partial.trim();
    let partial_chars = partial_trimmed.chars().count();
    if partial_chars < 2 || !partial_trimmed.chars().all(|c| c.is_alphabetic()) {
        return None;
    }

    let target_form = detect_expected_form(prev2, prev1, prefer_spanish)?;
    let folded_partial: String = partial_trimmed.chars().map(fold_es_char).collect();

    // Buscar mejor coincidencia en tabla: priorizar coincidencia exacta de forma objetivo,
    // evitando que verbos raros superen a raíces más directas (la forma más corta gana empate).
    let mut best: Option<(usize, String)> = None;
    let consider = |best: &mut Option<(usize, String)>, candidate: &str, rank: usize| {
        if let Some(sfx) = suffix_for_folded_partial(candidate, &folded_partial, partial_chars) {
            let score = rank * 100 + sfx.chars().count();
            if best.as_ref().is_none_or(|(b, _)| score < *b) {
                *best = Some((score, sfx));
            }
        }
    };

    match target_form {
        TargetForm::EsGerund => {
            // Priorizar gerundios exactos; para `está`/`están`/`estaba`/`estaban`, admitir
            // también participio adjetival (`está rot` -> `o`, `está hech` -> `o`).
            let p1_low = crate::predictive::spanish_grammar::strip_opening_punct(prev1.trim())
                .to_lowercase();
            let allow_adj_participle = matches!(
                p1_low.as_str(),
                "está" | "están" | "estaba" | "estaban" | "esta"
            );
            for v in ES_VERBS {
                consider(&mut best, v.gerund, 0);
                if allow_adj_participle {
                    consider(&mut best, v.participle, 1);
                }
            }
        }
        TargetForm::EsParticiple => {
            for v in ES_VERBS {
                consider(&mut best, v.participle, 0);
            }
        }
        TargetForm::EsInf => {
            for v in ES_VERBS {
                consider(&mut best, v.lemma, 0);
            }
        }
        TargetForm::EsSubj => {
            for v in ES_VERBS {
                consider(&mut best, v.subj_3sg, 0);
            }
        }
        TargetForm::EnIng => {
            let p1_low = crate::predictive::spanish_grammar::strip_opening_punct(prev1.trim())
                .to_ascii_lowercase();
            let allow_passive_participle = matches!(
                p1_low.as_str(),
                "is" | "are" | "am" | "was" | "were" | "been" | "it's" | "we're" | "they're"
                    | "you're" | "i'm" | "that's" | "he's" | "she's" | "isn't" | "aren't"
                    | "wasn't" | "weren't"
            );
            for v in EN_VERBS {
                consider(&mut best, v.ing, 0);
                if allow_passive_participle {
                    consider(&mut best, v.participle, 1);
                }
            }
        }
        TargetForm::EnParticiple => {
            for v in EN_VERBS {
                consider(&mut best, v.participle, 0);
            }
        }
        TargetForm::EnBase => {
            for v in EN_VERBS {
                consider(&mut best, v.base, 0);
            }
        }
        TargetForm::EnThirdSg => {
            for v in EN_VERBS {
                consider(&mut best, v.third_sg, 0);
            }
        }
    }

    // Ambiguo ES/EN: `has` sin señal previa (`prev2` ni `¿`/`¡`) puede caer al participio del otro idioma.
    // Si `prev2` o `¿`/`¡` ya desambiguó el idioma (`it has`, `ya has`, `¿has`), NUNCA cruzar de idioma.
    let p1_stripped = crate::predictive::spanish_grammar::strip_opening_punct(prev1.trim());
    if best.is_none() && p1_stripped.eq_ignore_ascii_case("has") {
        let has_es_open_punct = crate::predictive::spanish_grammar::has_spanish_open_punct(prev1)
            || prev2.is_some_and(crate::predictive::spanish_grammar::has_spanish_open_punct);
        let p2_low = prev2
            .map(|s| {
                crate::predictive::spanish_grammar::strip_opening_punct(s.trim()).to_lowercase()
            })
            .unwrap_or_default();
        let p2_fold = fold_spanish(&p2_low);
        let lang_locked =
            has_es_open_punct || is_es_has_prev2(p2_fold.as_str()) || is_en_has_prev2(p2_low.as_str());
        if !lang_locked {
            if target_form == TargetForm::EsParticiple {
                for v in EN_VERBS {
                    consider(&mut best, v.participle, 1);
                }
            } else if target_form == TargetForm::EnParticiple {
                for v in ES_VERBS {
                    consider(&mut best, v.participle, 1);
                }
            }
        }
    }

    best.map(|(_, sfx)| sfx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflects_spanish_contextual_verbs() {
        assert_eq!(
            inflect_partial_verb(None, "está", "corr", true).as_deref(),
            Some("iendo")
        );
        assert_eq!(
            inflect_partial_verb(None, "sigue", "fall", true).as_deref(),
            Some("ando")
        );
        assert_eq!(
            inflect_partial_verb(None, "estaba", "compil", true).as_deref(),
            Some("ando")
        );
        assert_eq!(
            inflect_partial_verb(None, "están", "constru", true).as_deref(),
            Some("yendo")
        );
        assert_eq!(
            inflect_partial_verb(None, "para", "corr", true).as_deref(),
            Some("er")
        );
        assert_eq!(
            inflect_partial_verb(Some("para"), "que", "corr", true).as_deref(),
            Some("a")
        );
        assert_eq!(
            inflect_partial_verb(None, "ha", "rot", true).as_deref(),
            Some("o")
        );
        assert_eq!(
            inflect_partial_verb(None, "he", "hech", true).as_deref(),
            Some("o")
        );
        assert_eq!(
            inflect_partial_verb(None, "hemos", "resuelt", true).as_deref(),
            Some("o")
        );
        // `esta` (sin tilde) es demostrativo femenino, NO debe pedir gerundio.
        assert_eq!(inflect_partial_verb(None, "esta", "corr", true), None);
        // `está rot` admite participio adjetival -> `o`.
        assert_eq!(
            inflect_partial_verb(None, "está", "rot", true).as_deref(),
            Some("o")
        );
    }

    #[test]
    fn inflects_english_contextual_verbs() {
        assert_eq!(
            inflect_partial_verb(None, "is", "run", false).as_deref(),
            Some("ning")
        );
        assert_eq!(
            inflect_partial_verb(None, "are", "build", false).as_deref(),
            Some("ing")
        );
        assert_eq!(
            inflect_partial_verb(None, "was", "compil", false).as_deref(),
            Some("ing")
        );
        assert_eq!(
            inflect_partial_verb(None, "has", "brok", false).as_deref(),
            Some("en")
        );
        assert_eq!(
            inflect_partial_verb(None, "have", "writt", false).as_deref(),
            Some("en")
        );
        assert_eq!(
            inflect_partial_verb(None, "it", "compil", false).as_deref(),
            Some("es")
        );
        assert_eq!(
            inflect_partial_verb(None, "without", "break", false).as_deref(),
            Some("ing")
        );
        assert_eq!(
            inflect_partial_verb(None, "can", "compil", false).as_deref(),
            Some("e")
        );
        // `can` seguido de `it` no debe exigir 3ª sg `-s`.
        assert_eq!(inflect_partial_verb(Some("can"), "it", "compil", false), None);
    }

    #[test]
    fn lemmatizes_and_lists_forms_and_handles_utf8_safely() {
        assert_eq!(lemmatize_verb("corriendo"), Some("correr"));
        assert_eq!(lemmatize_verb("corre"), Some("correr"));
        assert_eq!(lemmatize_verb("corrido"), Some("correr"));
        assert_eq!(lemmatize_verb("corra"), Some("correr"));
        assert_eq!(lemmatize_verb("running"), Some("run"));
        assert_eq!(lemmatize_verb("runs"), Some("run"));
        assert_eq!(lemmatize_verb("ran"), Some("run"));
        assert!(verb_forms_for_lemma("correr").contains(&"corriendo"));
        assert!(verb_forms_for_lemma("run").contains(&"running"));

        // UTF-8 con tildes y ñ (sin panics) + regresiones de auditoría Neon R1.
        assert_eq!(
            inflect_partial_verb(None, "está", "diseñ", true).as_deref(),
            Some("ando")
        );
        assert_eq!(
            inflect_partial_verb(None, "para", "añad", true).as_deref(),
            Some("ir")
        );
        assert_eq!(lemmatize_verb("añadiendo"), Some("añadir"));
        assert_eq!(lemmatize_verb("diseñando"), Some("diseñar"));
        assert!(verb_forms_for_lemma("añadir").contains(&"añadiendo"));
        assert!(verb_forms_for_lemma("diseñar").contains(&"diseñando"));
        // Falsos lemas en preposiciones
        assert_eq!(lemmatize_verb("de"), None);
        assert_eq!(lemmatize_verb("para"), None);
        assert_eq!(lemmatize_verb("dé"), Some("dar"));
        // `esté` y participios cortos ES (`dado`)
        assert_eq!(
            inflect_partial_verb(None, "esté", "corr", true).as_deref(),
            Some("iendo")
        );
        assert!(is_es_participle("dado"));
        // `this`/`that` no corrompen sustantivos a 3ª sg `-s`
        assert_eq!(inflect_partial_verb(None, "this", "test", false), None);
        assert_eq!(inflect_partial_verb(None, "that", "file", false), None);
        // Voz pasiva EN (`is brok` -> `en`, `was writt` -> `en`)
        assert_eq!(
            inflect_partial_verb(None, "is", "brok", false).as_deref(),
            Some("en")
        );
        assert_eq!(
            inflect_partial_verb(None, "was", "writt", false).as_deref(),
            Some("en")
        );
        // Contexto `prev2` desambigua `has` y `to` independientemente de `prefer_spanish`
        assert_eq!(
            inflect_partial_verb(Some("it"), "has", "comp", true).as_deref(),
            Some("iled")
        );
        assert_eq!(
            inflect_partial_verb(Some("have"), "to", "compil", true).as_deref(),
            Some("e")
        );
        let _ = inflect_partial_verb(None, "está", "compilánd", true);
    }

    #[test]
    fn gerund_and_participle_predicates_avoid_noun_false_positives() {
        assert!(is_es_gerund("corriendo"));
        assert!(is_es_gerund("construyendo"));
        assert!(!is_es_gerund("cuando"));
        assert!(!is_es_gerund("comando"));
        assert!(is_es_participle("roto"));
        assert!(is_es_participle("resuelto"));
        assert!(is_es_participle_noun("estado"));
        assert!(is_es_participle_noun("resultado"));
        assert!(is_en_gerund("using"));
        assert!(is_en_gerund("doing"));
        assert!(is_en_gerund("going"));
        assert!(!is_en_gerund("string"));
    }
}
