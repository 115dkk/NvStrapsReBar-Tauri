import { useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { Icon } from "./icons";

export type SelectOption = { value: string; label: string };

/** Rows that PageUp and PageDown move. */
const PAGE_ROWS = 8;
/** Keys typed within this time make one search. */
const TYPEAHEAD_MS = 700;
/** Space between the control and its list, and between the list and the window edge. */
const GAP = 4;
const EDGE = 8;
const MAX_LIST_HEIGHT = 320;
/**
 * The list opens downwards, as a native list does, when this much of it fits below the control:
 * five 36 px rows and the list's padding. Only with less room there and more room above does it
 * open upwards. 1.1.13 turned up whenever the whole list did not fit below (issue #89).
 */
const MIN_ROOM_BELOW = 5 * 36 + 12;

type Placement = { left: number; width: number; top?: number; bottom?: number; maxHeight: number };

/** Room for a scroll bar the engine has not laid out yet (GTK's is narrower). */
const SCROLL_BAR_ROOM = 16;

/**
 * The width the list needs to show its longest option on one line, with its scroll bar.
 * WebKitGTK has not given the list its scroll bar yet when this runs (the list's width and its
 * inner width are equal), and the bar it adds later took the end of the longest option.
 */
const listWidth = (list: HTMLUListElement, maxHeight: number) => {
        list.style.maxHeight = `${maxHeight}px`;
        const style = getComputedStyle(list);
        const bar = list.offsetWidth - list.clientWidth;
        const overflows = list.scrollHeight > list.clientHeight + 1;
        const frame = (overflows && bar === 0 ? SCROLL_BAR_ROOM : bar) + parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
        let widest = 0;
        for (const item of list.children as HTMLCollectionOf<HTMLElement>) {
                const label = item.firstElementChild as HTMLElement | null;
                if (label) widest = Math.max(widest, item.offsetWidth - label.offsetWidth + label.scrollWidth);
        }
        return Math.ceil(widest + frame);
};

/**
 * A drop-down choice drawn by the app (a select-only combobox).
 *
 * A native `<select>` opens a list the platform draws: on Linux WebKitGTK hands it to GTK, which
 * paints it in the desktop theme, so it looked unlike the rest of the app (issue #91). This one
 * draws its list itself and keeps the keyboard behaviour of a select: Space, Enter and the arrow
 * keys open it, the arrow keys, Home, End, Page Up and Page Down move, typing jumps to a matching
 * option, Enter, Space and Tab choose, and Escape closes and keeps the choice.
 *
 * The control is as wide as the longest option, as a native select is, so a new choice does not
 * move the controls around it.
 */
export const Select = ({ id, label, value, options, onChange, disabled = false, describedBy }: {
        id?: string;
        /** The control's accessible name. */
        label: string;
        value: string;
        options: readonly SelectOption[];
        onChange: (value: string) => void;
        disabled?: boolean;
        describedBy?: string;
}) => {
        const ownId = useId();
        const controlId = id ?? `${ownId}-control`;
        const listId = `${ownId}-list`;
        const optionId = (index: number) => `${ownId}-option-${index}`;
        const control = useRef<HTMLButtonElement>(null);
        const list = useRef<HTMLUListElement>(null);
        const [open, setOpen] = useState(false);
        const [active, setActive] = useState(-1);
        const [placement, setPlacement] = useState<Placement | null>(null);
        const typed = useRef({ text: "", at: 0 });
        /** A Space that opened the list or chose an option must not undo that if its keyup clicks the control. */
        const skipClick = useRef(false);
        /** The next placement scrolls the chosen option to the middle of the list. */
        const centre = useRef(false);
        /** The list's own width (its longest option), read once each time it opens. */
        const naturalWidth = useRef(0);
        /**
         * The pointer, not a key, picked the active option. The list then stays where it is: an
         * option half out of view at its edge is not scrolled in under a resting pointer, which
         * moved the list along by itself (issue #89).
         */
        const pointed = useRef(false);
        const selected = options.findIndex((option) => option.value === value);
        const last = options.length - 1;

        const show = (index: number) => {
                if (!open) centre.current = true;
                pointed.current = false;
                setActive(index);
                setOpen(true);
        };
        const close = (refocus: boolean) => {
                setOpen(false);
                setPlacement(null);
                if (refocus) control.current?.focus();
        };
        const choose = (index: number, refocus = true) => {
                close(refocus);
                const option = options[index];
                if (option && option.value !== value) onChange(option.value);
        };

        useEffect(() => {
                if (disabled) {
                        setOpen(false);
                        setPlacement(null);
                }
        }, [disabled]);

        // Under the control, or above it when too little of it fits below. The list is fixed to the
        // app frame (`.nv-app` contains its fixed descendants), so scrolling the page cannot cut it
        // off; it follows the control while the page scrolls. It has the control's edges, and only
        // an option longer than the control widens it, evenly on both sides, inside the window.
        useLayoutEffect(() => {
                if (!open) return;
                naturalWidth.current = 0;
                const place = () => {
                        const box = control.current?.getBoundingClientRect();
                        const frame = control.current?.closest(".nv-app")?.getBoundingClientRect();
                        if (!box || !frame) return;
                        const wanted = Math.min(list.current?.scrollHeight ?? MAX_LIST_HEIGHT, MAX_LIST_HEIGHT);
                        const below = frame.bottom - box.bottom - GAP - EDGE;
                        const above = box.top - frame.top - GAP - EDGE;
                        const up = below < Math.min(wanted, MIN_ROOM_BELOW) && above > below;
                        const maxHeight = Math.max(0, Math.min(MAX_LIST_HEIGHT, up ? above : below));
                        if (!naturalWidth.current && list.current) naturalWidth.current = listWidth(list.current, maxHeight);
                        const width = Math.min(Math.max(naturalWidth.current, box.width), frame.width - 2 * EDGE);
                        const centred = box.left - frame.left - (width - box.width) / 2;
                        const left = Math.min(Math.max(centred, EDGE), frame.width - EDGE - width);
                        setPlacement({
                                left,
                                width,
                                ...(up ? { bottom: frame.bottom - box.top + GAP } : { top: box.bottom - frame.top + GAP }),
                                maxHeight,
                        });
                };
                place();
                const onScroll = (event: Event) => {
                        if (event.target !== list.current) place();
                };
                addEventListener("resize", place);
                addEventListener("scroll", onScroll, true);
                return () => {
                        removeEventListener("resize", place);
                        removeEventListener("scroll", onScroll, true);
                };
        }, [open]);

        // Keep the active option in view: in the middle when the list opens, at the nearest edge
        // after a key moved it.
        useLayoutEffect(() => {
                const box = list.current;
                const item = box?.children[active] as HTMLElement | undefined;
                if (!open || !placement || !box || !item || pointed.current) return;
                if (centre.current) {
                        centre.current = false;
                        box.scrollTop = item.offsetTop - (box.clientHeight - item.offsetHeight) / 2;
                } else if (item.offsetTop < box.scrollTop) {
                        box.scrollTop = item.offsetTop;
                } else if (item.offsetTop + item.offsetHeight > box.scrollTop + box.clientHeight) {
                        box.scrollTop = item.offsetTop + item.offsetHeight - box.clientHeight;
                }
        }, [open, active, placement]);

        useEffect(() => {
                if (!open) return;
                const away = (event: MouseEvent) => {
                        const target = event.target as Node;
                        if (!control.current?.contains(target) && !list.current?.contains(target)) {
                                setOpen(false);
                                setPlacement(null);
                        }
                };
                addEventListener("mousedown", away);
                return () => removeEventListener("mousedown", away);
        }, [open]);

        /** The option a typed text points to; one letter typed again moves on to the next match. */
        const typeahead = (key: string) => {
                const now = performance.now();
                const text = (now - typed.current.at > TYPEAHEAD_MS ? "" : typed.current.text) + key.toLocaleLowerCase();
                typed.current = { text, at: now };
                const repeated = [...text].every((letter) => letter === text[0]);
                const query = repeated ? text[0] : text;
                const from = open ? active : selected;
                const start = repeated ? from + 1 : Math.max(from, 0);
                for (let step = 0; step < options.length; step++) {
                        const index = (start + step + options.length) % options.length;
                        if (options[index].label.toLocaleLowerCase().startsWith(query)) return index;
                }
                return -1;
        };
        const typing = () => typed.current.text !== "" && performance.now() - typed.current.at <= TYPEAHEAD_MS;

        const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
                const from = active < 0 ? Math.max(selected, 0) : active;
                const move = (index: number) => {
                        event.preventDefault();
                        pointed.current = false;
                        if (open) setActive(index);
                        else show(index);
                };
                switch (event.key) {
                        case "ArrowDown":
                                if (!open || event.altKey) return move(open ? from : Math.max(selected, 0));
                                return move(Math.min(from + 1, last));
                        case "ArrowUp":
                                if (open && event.altKey) {
                                        event.preventDefault();
                                        return choose(from);
                                }
                                return move(open ? Math.max(from - 1, 0) : Math.max(selected, 0));
                        case "Home":
                                return move(0);
                        case "End":
                                return move(last);
                        case "PageDown":
                                if (open) move(Math.min(from + PAGE_ROWS, last));
                                return;
                        case "PageUp":
                                if (open) move(Math.max(from - PAGE_ROWS, 0));
                                return;
                        case "Enter":
                                if (!open) return;
                                event.preventDefault();
                                return choose(from);
                        case " ":
                                // While a search is being typed, Space is part of it.
                                if (typing()) break;
                                event.preventDefault();
                                skipClick.current = true;
                                return open ? choose(from) : show(Math.max(selected, 0));
                        case "Escape":
                                if (!open) return;
                                event.preventDefault();
                                event.stopPropagation();
                                return close(true);
                        case "Tab":
                                if (open) choose(from, false);
                                return;
                }
                if (event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
                        const index = typeahead(event.key);
                        event.preventDefault();
                        if (index >= 0) move(index);
                }
        };

        const listStyle: CSSProperties = placement
                ? { left: placement.left, width: placement.width, top: placement.top, bottom: placement.bottom, maxHeight: placement.maxHeight }
                : { visibility: "hidden" };

        return (
                <>
                        <button
                                ref={control}
                                id={controlId}
                                type="button"
                                role="combobox"
                                className="nv-select nv-select-control"
                                aria-label={label}
                                aria-describedby={describedBy}
                                aria-haspopup="listbox"
                                aria-expanded={open}
                                aria-controls={listId}
                                aria-activedescendant={open && active >= 0 ? optionId(active) : undefined}
                                disabled={disabled}
                                onClick={() => {
                                        if (skipClick.current) {
                                                skipClick.current = false;
                                                return;
                                        }
                                        if (open) close(true);
                                        else show(Math.max(selected, 0));
                                }}
                                onKeyDown={onKeyDown}
                                onKeyUp={(event) => {
                                        // The click a Space keyup makes comes before this timer runs.
                                        if (event.key === " ") setTimeout(() => (skipClick.current = false), 0);
                                }}
                        >
                                <span className="nv-select-value">
                                        {options.map((option, index) => (
                                                <span key={option.value} className={index === selected ? "nv-select-current" : "nv-select-sizer"} aria-hidden={index === selected ? undefined : true}>
                                                        {option.label}
                                                </span>
                                        ))}
                                </span>
                                <Icon name="chevron" />
                        </button>
                        <ul
                                ref={list}
                                id={listId}
                                role="listbox"
                                className="nv-select-list"
                                aria-labelledby={controlId}
                                hidden={!open}
                                style={listStyle}
                                // Inside a <label> a click on the list would also press the control.
                                onClick={(event) => event.preventDefault()}
                        >
                                {options.map((option, index) => (
                                        <li
                                                key={option.value}
                                                id={optionId(index)}
                                                role="option"
                                                aria-selected={index === selected}
                                                className={index === active ? "active" : undefined}
                                                // The control keeps the focus; the list only shows where it is.
                                                onMouseDown={(event) => event.preventDefault()}
                                                onMouseMove={() => {
                                                        pointed.current = true;
                                                        setActive(index);
                                                }}
                                                onClick={() => choose(index)}
                                        >
                                                <span>{option.label}</span>
                                        </li>
                                ))}
                        </ul>
                </>
        );
};
