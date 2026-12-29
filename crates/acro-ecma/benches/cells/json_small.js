function run(){let s=0;for(let i=0;i<10000;i++){const o=JSON.parse('{"a":1,"b":[1,2,3],"c":"x"}');s+=JSON.stringify(o).length+o.b[1];}return s;}run()
