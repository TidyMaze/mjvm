import scala.collection.mutable
sealed trait Shape; case class Circle(r: Double) extends Shape; case class Rect(w: Int, h: Int = 2) extends Shape
object TScala { implicit class Ops(val i: Int) { def sq: Int = i * i }
  def area(s: Shape): Double = s match { case Circle(r) => math.Pi * r * r; case Rect(w, h) if w == h => w.sq; case Rect(w, h) => w * h }
  lazy val fibs: LazyList[BigInt] = BigInt(0) #:: BigInt(1) #:: fibs.zip(fibs.tail).map { case (a, b) => a + b }
  lazy val z = { println("lazy"); 42 }
  def main(a: Array[String]): Unit = { println(List(Circle(1), Rect(3), Rect(2)).map(area)); println((1 to 10).filter(_ % 2 == 0).groupBy(_ % 3).toSeq.sortBy(_._1)); println(fibs.take(50).last); val m = mutable.HashMap("a" -> 1); m("b") = 2; println(m.values.sum + z + z); println(s"${Rect(5)} ${"x" * 3} ${f"${1.5}%.2f"}"); println(Vector.tabulate(100)(identity).foldLeft(0)(_ + _)); val r = """(\d+)-(\w+)""".r; "12-ab" match { case r(n, w) => println(n.toInt + 1 + w) }; println(for { x <- Option(3); y <- Some(4) } yield x * y); println(Map(1 -> "x").updated(2, "y").toList.sorted); try { sys.error("boom") } catch { case e: RuntimeException => println(e.getMessage) }; println(List(3, 1, 2).sorted.mkString("[", ",", "]")); println(scala.util.Try("x".toInt).isFailure) } }
