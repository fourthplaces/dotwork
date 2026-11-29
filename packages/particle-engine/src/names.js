/* ============================================================
   NAMES AS NUMBERS

   Whose a dot is, is said in names: its entity, the form of it, the place. Rows of dots hold numbers, so that many
   can be compared quickly. This gives each name a number: the same name is always the same number, and two names
   never share one.

   ONE TABLE FOR ONE BOOK. Two pictures can tell which of their dots are the same only if their names were numbered
   by the same table; so a book makes one, and every picture of it uses that.
   ============================================================ */
const numbered = () => {
  const table = new Map();
  return name => {
    let number = table.get(name);
    if (number === undefined) {
      number = table.size;
      table.set(name, number);
    }
    return number;
  };
};

export { numbered };
