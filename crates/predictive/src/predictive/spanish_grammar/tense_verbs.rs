//! Tabla compacta de formas verbales irregulares y trampas de sufijo en español (`$0`, `<0.01 ms`).

use super::tense::{EsPerson, EsTense, EsVerbSignature};

#[inline]
const fn sig(tense: EsTense, person: Option<EsPerson>) -> EsVerbSignature {
    EsVerbSignature { tense, person }
}

pub(super) fn is_non_verb_suffix_trap(fold: &str) -> bool {
    matches!(
        fold,
        "categoria" | "memoria" | "historia" | "teoria" | "galeria" | "bateria" | "libreria"
            | "ingenieria" | "auditoria" | "telemetria" | "mayoria" | "minoria" | "energia"
            | "tecnologia" | "metodologia" | "estrategia" | "analogia" | "secretaria"
            | "primaria" | "secundaria" | "diaria" | "necesaria" | "ordinaria" | "bancaria"
            | "sanitaria" | "alimentaria" | "inmobiliaria" | "imaginaria" | "solitaria"
            | "voluntaria" | "contraria" | "arbitraria" | "precario" | "usuario" | "diccionario"
            | "comentario" | "formulario" | "escenario" | "calendario" | "horario" | "salario"
            | "armario" | "repositorio" | "directorio" | "escritorio" | "laboratorio"
            | "territorio" | "accesorio" | "obligatorio" | "aleatorio" | "provisorio"
            | "triste" | "chiste" | "despiste" | "contraste" | "desgaste" | "guaran"
            | "aleman" | "capitan" | "volcan" | "iman" | "plan" | "pan" | "gran" | "tan"
            | "mas" | "detras" | "ademas" | "jamas" | "quizas" | "atras" | "compas"
            | "cafe" | "comite" | "bebe" | "pie" | "fe" | "te" | "se" | "de"
            | "cafeteria" | "panaderia" | "papeleria" | "ferreteria" | "pasteleria" | "pizzeria"
            | "joyeria" | "peluqueria" | "cerveceria" | "heladeria" | "mensajeria" | "paqueteria"
            | "loteria" | "tuberia" | "tonteria" | "comisaria" | "notaria" | "maquinaria"
            | "artilleria" | "caballeria" | "infanteria" | "brujeria" | "groseria" | "porqueria"
            | "caceria"
    )
}

pub(super) fn lookup_irregular_verb(low: &str) -> Option<EsVerbSignature> {
    match low {
        // 1ª singular presente
        "soy" | "estoy" | "voy" | "tengo" | "quiero" | "puedo" | "hago" | "digo" | "pongo"
        | "vengo" | "salgo" | "veo" | "sé" | "creo" | "pienso" | "necesito" | "sigo" | "llevo"
        | "uso" | "busco" | "pruebo" | "reviso" | "cambio" | "dejo" | "paso" | "acabo" | "suelo" => {
            Some(sig(EsTense::Present, Some(EsPerson::Sg1)))
        }
        // 2ª singular presente
        "eres" | "estás" | "vas" | "tienes" | "quieres" | "puedes" | "haces" | "dices" | "pones"
        | "vienes" | "sales" | "ves" | "sabes" | "crees" | "piensas" | "necesitas" | "sigues" => {
            Some(sig(EsTense::Present, Some(EsPerson::Sg2)))
        }
        // 3ª singular presente
        "es" | "está" | "va" | "tiene" | "quiere" | "puede" | "hace" | "dice" | "pone" | "viene"
        | "sale" | "ve" | "sabe" | "cree" | "piensa" | "necesita" | "sigue" | "funciona"
        | "falla" | "compila" | "pasa" | "queda" | "parece" | "falta" | "sirve" | "vale" => {
            Some(sig(EsTense::Present, Some(EsPerson::Sg3)))
        }
        // 1ª plural presente / compuesto
        "somos" | "estamos" | "vamos" | "hemos" | "tenemos" | "queremos" | "podemos" | "hacemos"
        | "decimos" | "ponemos" | "venimos" | "salimos" | "vemos" | "sabemos" | "creemos" => {
            Some(sig(EsTense::Present, Some(EsPerson::Pl1)))
        }
        // 3ª plural presente
        "son" | "están" | "van" | "han" | "tienen" | "quieren" | "pueden" | "hacen" | "dicen"
        | "ponen" | "vienen" | "salen" | "ven" | "saben" | "creen" | "funcionan" | "fallan"
        | "compilan" | "pasan" | "quedan" | "parecen" | "faltan" | "sirven" | "valen" => {
            Some(sig(EsTense::Present, Some(EsPerson::Pl3)))
        }
        // Pretérito indefinido irregular
        "fui" | "estuve" | "tuve" | "hice" | "pude" | "dije" | "puse" | "vine" | "supe" | "quise"
        | "di" | "vi" | "traje" => Some(sig(EsTense::Preterite, Some(EsPerson::Sg1))),
        "fuiste" | "estuviste" | "tuviste" | "hiciste" | "pudiste" | "dijiste" | "pusiste"
        | "viniste" | "supiste" | "quisiste" | "diste" | "viste" => {
            Some(sig(EsTense::Preterite, Some(EsPerson::Sg2)))
        }
        "fue" | "estuvo" | "tuvo" | "hizo" | "pudo" | "dijo" | "puso" | "vino" | "supo" | "quiso"
        | "dio" | "vio" | "hubo" | "trajo" => Some(sig(EsTense::Preterite, Some(EsPerson::Sg3))),
        "fuimos" | "estuvimos" | "tuvimos" | "hicimos" | "pudimos" | "dijimos" | "pusimos"
        | "vinimos" | "supimos" | "quisimos" | "dimos" | "vimos" => {
            Some(sig(EsTense::Preterite, Some(EsPerson::Pl1)))
        }
        "fueron" | "estuvieron" | "tuvieron" | "hicieron" | "pudieron" | "dijeron" | "pusieron"
        | "vinieron" | "supieron" | "quisieron" | "dieron" | "vieron" | "trajeron" => {
            Some(sig(EsTense::Preterite, Some(EsPerson::Pl3)))
        }
        // Imperfecto irregular
        "era" | "iba" | "veía" | "había" | "tenía" | "podía" | "quería" | "hacía" | "sabía"
        | "decía" | "venía" | "ponía" | "salía" | "debía" => Some(sig(EsTense::Imperfect, None)),
        "eras" | "ibas" | "veías" | "habías" | "tenías" | "podías" | "querías" | "hacías" => {
            Some(sig(EsTense::Imperfect, Some(EsPerson::Sg2)))
        }
        "éramos" | "íbamos" | "veíamos" | "habíamos" | "teníamos" | "podíamos" | "queríamos" => {
            Some(sig(EsTense::Imperfect, Some(EsPerson::Pl1)))
        }
        "eran" | "iban" | "veían" | "habían" | "tenían" | "podían" | "querían" | "hacían"
        | "sabían" | "decían" | "venían" | "ponían" | "salían" => {
            Some(sig(EsTense::Imperfect, Some(EsPerson::Pl3)))
        }
        // Futuro irregular
        "seré" | "estaré" | "iré" | "haré" | "podré" | "tendré" | "habré" | "diré" | "pondré"
        | "saldré" | "vendré" | "sabré" | "querré" | "valdré" => {
            Some(sig(EsTense::Future, Some(EsPerson::Sg1)))
        }
        "serás" | "estarás" | "irás" | "harás" | "podrás" | "tendrás" | "habrás" | "dirás"
        | "pondrás" | "saldrás" | "vendrás" | "sabrás" | "querrás" => {
            Some(sig(EsTense::Future, Some(EsPerson::Sg2)))
        }
        "será" | "estará" | "irá" | "hará" | "podrá" | "tendrá" | "habrá" | "dirá" | "pondrá"
        | "saldrá" | "vendrá" | "sabrá" | "querrá" | "valdrá" => {
            Some(sig(EsTense::Future, Some(EsPerson::Sg3)))
        }
        "seremos" | "estaremos" | "iremos" | "haremos" | "podremos" | "tendremos" | "habremos"
        | "diremos" | "pondremos" | "saldremos" | "vendremos" | "sabremos" | "querremos" => {
            Some(sig(EsTense::Future, Some(EsPerson::Pl1)))
        }
        "serán" | "estarán" | "irán" | "harán" | "podrán" | "tendrán" | "habrán" | "dirán"
        | "pondrán" | "saldrán" | "vendrán" | "sabrán" | "querrán" | "valdrán" => {
            Some(sig(EsTense::Future, Some(EsPerson::Pl3)))
        }
        // Condicional irregular
        "sería" | "estaría" | "iría" | "haría" | "podría" | "tendría" | "habría" | "diría"
        | "pondría" | "saldría" | "vendría" | "sabría" | "querría" | "valdría" | "debería"
        | "gustaría" | "preferiría" => Some(sig(EsTense::Conditional, None)),
        "serías" | "estarías" | "harías" | "podrías" | "tendrías" | "habrías" | "deberías" => {
            Some(sig(EsTense::Conditional, Some(EsPerson::Sg2)))
        }
        "seríamos" | "estaríamos" | "haríamos" | "podríamos" | "tendríamos" | "habríamos"
        | "deberíamos" => Some(sig(EsTense::Conditional, Some(EsPerson::Pl1))),
        "serían" | "estarían" | "harían" | "podrían" | "tendrían" | "habrían" | "deberían" => {
            Some(sig(EsTense::Conditional, Some(EsPerson::Pl3)))
        }
        // Subjuntivo imperfecto irregular
        "fuera" | "fuese" | "hubiera" | "hubiese" | "tuviera" | "tuviese" | "pudiera" | "pudiese"
        | "hiciera" | "hiciese" | "dijera" | "pusiera" | "viniera" | "supiera" | "quisiera"
        | "estuviera" | "estuviese" | "diera" | "viera" => {
            Some(sig(EsTense::SubjImperfect, None))
        }
        "fueras" | "hubieras" | "tuvieras" | "pudieras" | "hicieras" | "estuvieras" => {
            Some(sig(EsTense::SubjImperfect, Some(EsPerson::Sg2)))
        }
        "fuéramos" | "hubiéramos" | "tuviéramos" | "pudiéramos" | "hiciéramos" | "estuviéramos" => {
            Some(sig(EsTense::SubjImperfect, Some(EsPerson::Pl1)))
        }
        "fueran" | "fuesen" | "hubieran" | "hubiesen" | "tuvieran" | "pudieran" | "hicieran"
        | "estuvieran" | "dijeran" | "quisieran" => {
            Some(sig(EsTense::SubjImperfect, Some(EsPerson::Pl3)))
        }
        // Subjuntivo presente irregular
        "sea" | "esté" | "haya" | "tenga" | "pueda" | "haga" | "vaya" | "sepa" | "diga" | "ponga"
        | "venga" | "salga" | "vea" | "dé" => Some(sig(EsTense::SubjPresent, None)),
        "seas" | "estés" | "hayas" | "tengas" | "puedas" | "hagas" | "vayas" | "sepas" => {
            Some(sig(EsTense::SubjPresent, Some(EsPerson::Sg2)))
        }
        "seamos" | "estemos" | "hayamos" | "tengamos" | "podamos" | "hagamos" | "vayamos" => {
            Some(sig(EsTense::SubjPresent, Some(EsPerson::Pl1)))
        }
        "sean" | "estén" | "hayan" | "tengan" | "puedan" | "hagan" | "vayan" | "sepan" => {
            Some(sig(EsTense::SubjPresent, Some(EsPerson::Pl3)))
        }
        _ => None,
    }
}
