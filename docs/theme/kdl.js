(function () {
    if (!window.hljs) return;

    hljs.registerLanguage("kdl", function (hljs) {
        const STRING = {
            className: "string",
            variants: [
                { begin: /r(#*)"/, end: /"\1/ },
                { begin: /"/, end: /"/, contains: [hljs.BACKSLASH_ESCAPE] },
            ],
        };
        const NUMBER = {
            className: "number",
            begin: /(?<![\w-])[+-]?(0x[0-9a-fA-F_]+|0o[0-7_]+|0b[01_]+|\d[\d_]*(\.\d[\d_]*)?([eE][+-]?\d+)?)(?![\w-])/,
            relevance: 0,
        };
        const LITERAL = {
            className: "literal",
            begin: /#?\b(true|false|null|inf|-inf|nan)\b/,
        };
        const TYPE = { className: "type", begin: /\(/, end: /\)/ };
        const PROPERTY = {
            className: "attr",
            begin: /[^\s{}()\[\]\/\\;=",]+(?==)/,
        };
        const NODE = {
            className: "title",
            begin: /(?<=(?:^|\n|[{;])[ \t]*)[^\s{}()\[\]\/\\;=",#]+/,
            relevance: 0,
        };
        const SLASHDASH = {
            className: "comment",
            begin: /\/-/,
        };

        return {
            name: "KDL",
            contains: [
                hljs.C_LINE_COMMENT_MODE,
                hljs.C_BLOCK_COMMENT_MODE,
                SLASHDASH,
                TYPE,
                STRING,
                PROPERTY,
                LITERAL,
                NUMBER,
                NODE,
            ],
        };
    });

    document.querySelectorAll("code.language-kdl").forEach(function (block) {
        block.textContent = block.textContent;
        hljs.highlightBlock(block);
    });
})();
