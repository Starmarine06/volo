package io.github.starmarine06.volo;

/** Search engines the user can switch between. The template's %s is replaced by the query. */
public final class SearchEngines {

    public static final class Engine {
        public final String id;
        public final String name;
        public final String template;

        Engine(String id, String name, String template) {
            this.id = id;
            this.name = name;
            this.template = template;
        }
    }

    public static final Engine DUCKDUCKGO = new Engine("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q=%s");
    public static final Engine GOOGLE = new Engine("google", "Google", "https://www.google.com/search?q=%s");
    public static final Engine BING = new Engine("bing", "Bing", "https://www.bing.com/search?q=%s");
    public static final Engine BRAVE = new Engine("brave", "Brave Search", "https://search.brave.com/search?q=%s");
    public static final Engine ECOSIA = new Engine("ecosia", "Ecosia", "https://www.ecosia.org/search?q=%s");
    public static final Engine STARTPAGE = new Engine("startpage", "Startpage", "https://www.startpage.com/sp/search?query=%s");

    public static final Engine[] ALL = {DUCKDUCKGO, GOOGLE, BING, BRAVE, ECOSIA, STARTPAGE};

    private SearchEngines() {}

    /** The engine with this id, or DuckDuckGo when the id is unknown. */
    public static Engine byId(String id) {
        for (Engine e : ALL) {
            if (e.id.equals(id)) {
                return e;
            }
        }
        return DUCKDUCKGO;
    }
}
